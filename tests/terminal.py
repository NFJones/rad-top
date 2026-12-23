"""Exercise the installed or debug binary with a real PTY and a synthetic Radiance server."""
import contextlib
import http.server
import json
import os
import pathlib
import pty
import select
import signal
import subprocess
import sys
import tempfile
import termios
import threading
import time
import unittest
import urllib.parse


BIN = os.environ.get('RAD_TOP_BIN', 'target/debug/rad-top')
ENV = {k: v for k, v in os.environ.items() if not k.startswith(('RAD_TOP_', 'RADIANCE_'))}
ENV.update(TERM='xterm-256color', NO_COLOR='1')
NAME = 'nano / v2+test'


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        server = self.server
        url = urllib.parse.urlsplit(self.path)
        params = urllib.parse.parse_qs(url.query)
        model = params.get('model', [None])[0]
        scope = 'catalog' if url.path == '/base/v1/models' else model or 'fleet'
        server.events.append((scope, time.monotonic(), params))
        if url.path not in ('/base/history', '/base/v1/models'):
            return self.send_error(404)
        if self.headers.get('Authorization') != 'Bearer fixture-only':
            return self.send_error(401)
        if scope == 'fleet':
            server.clock += 1
            if server.delay:
                time.sleep(server.delay)
        now = server.clock
        status = server.errors.get(scope, 200)
        if status != 200:
            data = {'error': 'do-not-print-this-body'}
        elif scope == 'catalog':
            data = {'data': [{'id': 'pool', 'pool': [NAME, 'cold'], 'routes_to': NAME}]}
        elif scope == 'fleet':
            models = [dict(id=NAME, state='resident', in_flight=1, waiting=0, max_in_flight=3,
                           vram_bytes_by_card={'0': 2**30}),
                      dict(id='pool', state='resident', in_flight=1, waiting=0),
                      dict(id='adapter', state='resident', parent=NAME, adapter=True),
                      dict(id='cold', state='cold', in_flight=0, waiting=0)]
            data = dict(t=[now], c={}, live=dict(version='fixture', uptime_s=now, models=models,
                        cards=[dict(card=0, vram_bytes=4*2**30, free_bytes=2**30, busy=0.5)]))
        else:
            data = dict(t=[now], c={'decode': [88.5], 'prefill': [0], 'accept': [0.75]},
                        live=dict(running=1, kv_tokens_used=2000, kv_tokens_total=4000,
                                  prefix_hit_rate=0.5, step_open_phase=1),
                        requests=[dict(id='private-request-id', at=now*1000, ttft=0.125)])
        body = json.dumps(data).encode() if status != 299 else b'invalid'
        self.send_response(200 if status in (298, 299) else status)
        if status == 302:
            self.send_header('Location', '/must-not-follow')
        self.send_header('Content-Length', str(2**25 if status == 298 else len(body)))
        self.end_headers()
        with contextlib.suppress(BrokenPipeError, ConnectionResetError):
            self.wfile.write(body)


@contextlib.contextmanager
def fixture():
    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler) as srv:
        srv.events, srv.errors, srv.clock, srv.delay = [], {}, 1000, 0
        srv.url = f'http://127.0.0.1:{srv.server_port}/base'
        thread = threading.Thread(target=srv.serve_forever, args=(0.05,), daemon=True)
        thread.start()
        try:
            yield srv
        finally:
            srv.shutdown()
            thread.join(2)


class Screen:
    def __init__(self, *args):
        self.master, self.slave = pty.openpty()
        self.old = termios.tcgetattr(self.slave)
        termios.tcsetwinsize(self.slave, (32, 120))
        self.proc = subprocess.Popen([BIN, '--ascii', *args], stdin=self.slave, stdout=self.slave,
                                     stderr=self.slave, env={**ENV, 'RADIANCE_API_KEY': 'fixture-only'})
        self.output = bytearray()

    def read_until(self, condition, timeout=4):
        deadline = time.monotonic() + timeout
        while not condition():
            if time.monotonic() >= deadline:
                raise AssertionError(f'Terminal condition failed: {self.output[-350:]!r}')
            if select.select([self.master], [], [], 0.05)[0]:
                self.output.extend(os.read(self.master, 65536))

    def send(self, keys):
        os.write(self.master, keys)

    def __enter__(self):
        return self

    def __exit__(self, kind, *_):
        try:
            if kind is None:
                self.read_until(lambda: b'\x1b[?1049l' in self.output)
                assert self.proc.wait(timeout=2) == 0
                assert termios.tcgetattr(self.slave) == self.old, 'Terminal attributes were not restored'
        finally:
            if self.proc.poll() is None:
                self.proc.kill()
                self.proc.wait(timeout=2)
            os.close(self.master)
            os.close(self.slave)


class Acceptance(unittest.TestCase):
    def test_private_local_key_lifecycle(self):
        # Give the prompt a controlling terminal, never the developer's actual TTY.
        with tempfile.TemporaryDirectory() as root, fixture() as srv:
            env = {**ENV, 'XDG_CONFIG_HOME': root, 'HOME': root}
            path = pathlib.Path(root) / 'rad-top' / 'radiance.key'

            def manage(*args):
                return subprocess.run([BIN, *args], env=env, text=True,
                                      capture_output=True, timeout=5)

            def save(value, expected=0):
                master, slave = pty.openpty()
                try:
                    original = termios.tcgetattr(slave)
                    setup = ('import fcntl,os,sys,termios; '
                             'fcntl.ioctl(0,termios.TIOCSCTTY,0); '
                             'os.execv(sys.argv[1],sys.argv[1:])')
                    with subprocess.Popen([sys.executable, '-c', setup, BIN, '--save-key'],
                                          env=env, start_new_session=True, stdin=slave,
                                          stdout=slave, stderr=slave) as proc:
                        try:
                            output = bytearray()
                            deadline = time.monotonic() + 4
                            while b'(hidden)' not in output or termios.tcgetattr(slave)[3] & termios.ECHO:
                                self.assertLess(time.monotonic(), deadline)
                                if select.select([master], [], [], .02)[0]:
                                    output.extend(os.read(master, 4096))
                            os.write(master, value + b'\n')
                            self.assertEqual(proc.wait(timeout=4), expected)
                            while select.select([master], [], [], 0)[0]:
                                output.extend(os.read(master, 4096))
                            self.assertNotIn(value, output)
                            self.assertEqual(termios.tcgetattr(slave), original)
                        finally:
                            if proc.poll() is None:
                                proc.kill()
                finally:
                    os.close(master)
                    os.close(slave)

            save(b'fixture-only')
            self.assertEqual(path.parent.stat().st_mode & 0o777, 0o700)
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            self.assertEqual(path.read_bytes(), b'fixture-only')
            # The mock server accepts this key, but is NOT the saved origin.
            self.assertIn('401', manage('--once', '--url', srv.url).stderr)
            self.assertEqual(manage('--once', '--url', srv.url, '--key-file', str(path)).returncode, 0)
            save(b'invalid input', expected=1)
            self.assertEqual(path.read_bytes(), b'fixture-only')
            save(b'replacement-only')
            self.assertEqual(path.read_bytes(), b'replacement-only')
            self.assertNotEqual(manage('--forget-key', '--url', srv.url).returncode, 0)
            self.assertTrue(path.exists())
            self.assertEqual(manage('--forget-key').returncode, 0)
            self.assertFalse(path.exists())
            self.assertEqual(manage('--forget-key').returncode, 0)

    def test_keyboard_resize_and_restore(self):
        with Screen('--demo') as screen:
            # Ratatui can skip blank cells with cursor moves, so match words.
            screen.read_until(lambda: b'134.0' in screen.output and b'details' in screen.output
                              and b'Prefill' in screen.output and b'background' in screen.output)
            self.assertNotIn(b'queues', screen.output)
            screen.send(b'j')
            screen.read_until(lambda: b'PINNED' in screen.output)
            screen.output.clear()
            screen.send(b'd')
            screen.read_until(lambda: b'overview' in screen.output)
            self.assertIn(b'queues', screen.output)
            self.assertIn(b'PINNED', screen.output)
            screen.output.clear()
            screen.send(b'\x1b')
            screen.read_until(lambda: b'details' in screen.output)
            self.assertIn(b'PINNED', screen.output)
            screen.send(b'a ?')
            screen.read_until(lambda: b'KEYS' in screen.output and b'PAUSED' in screen.output)
            screen.send(b'?')
            termios.tcsetwinsize(screen.slave, (10, 40))
            screen.proc.send_signal(signal.SIGWINCH)
            screen.read_until(lambda: b'Resize' in screen.output)
            termios.tcsetwinsize(screen.slave, (24, 80))
            screen.proc.send_signal(signal.SIGWINCH)
            screen.output.clear()
            screen.read_until(lambda: b'CAPACITY' in screen.output and b'Prefill' in screen.output)
            screen.output.clear()
            screen.send(b'd')
            screen.read_until(lambda: b'overview' in screen.output)
            self.assertIn(b'Experts', screen.output)
            screen.send(b'\x03')

    def test_one_shot_key_file_and_denials(self):
        with fixture() as srv, tempfile.TemporaryDirectory() as root:
            key = pathlib.Path(root) / 'fixture.key'
            key.write_text('fixture-only\n')
            key.chmod(0o600)
            def once():
                return subprocess.run([BIN, '--once', '--url', srv.url, '--key-file', str(key)],
                                      env=ENV, text=True, capture_output=True, timeout=8)
            result = once()
            self.assertEqual(result.returncode, 0, result.stderr)
            for text in ['1 active', '1 resident', '1 cold', '1/3', '88.5', '75%', 'Pool pool', '1 completed']:
                self.assertIn(text, result.stdout)
            self.assertNotIn('private-request-id', result.stdout)
            self.assertEqual([e[0] for e in srv.events], ['fleet', 'catalog', NAME])
            for status, expected in [(401, '401'), (403, '403'), (302, '302'), (298, 'size limit'), (299, 'Unsupported')]:
                srv.errors['fleet'] = status
                before = len(srv.events)
                result = once()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(expected, result.stderr)
                self.assertNotIn('do-not-print', result.stderr)
                self.assertNotIn('fixture-only', result.stderr)
                self.assertEqual(len(srv.events), before + 1)
            key.chmod(0o644)
            self.assertIn('private', once().stderr)

    def test_cursors_cadence_partial_auth_and_recovery(self):
        with fixture() as srv, Screen('--url', srv.url) as screen:
            srv.errors[NAME] = 403
            screen.read_until(lambda: b'403' in screen.output)
            screen.read_until(lambda: len(srv.events) >= 5)
            self.assertEqual([e[0] for e in srv.events[:5]], ['fleet', 'catalog', NAME, 'fleet', 'fleet'])
            self.assertTrue(1.7 < srv.events[4][1] - srv.events[0][1] < 2.6)
            self.assertEqual(srv.events[3][2]['since'], ['1001'])
            srv.errors.clear()
            screen.send(b'r')
            screen.read_until(lambda: b'88.5' in screen.output)
            screen.read_until(lambda: any(e[0] == NAME and float(e[2]['since'][0]) > 1000 for e in srv.events))
            srv.errors['fleet'] = 503
            screen.read_until(lambda: b'503' in screen.output)
            srv.errors.clear()
            screen.output.clear()
            screen.read_until(lambda: b'BUSY' in screen.output)
            screen.send(b'q')

    def test_slow_poll_does_not_overlap_or_block_quit(self):
        with fixture() as srv:
            srv.delay = 1.5
            with Screen('--url', srv.url) as screen:
                screen.read_until(lambda: len(srv.events) >= 1)
                screen.read_until(lambda: time.monotonic() - srv.events[0][1] >= 1.1)
                self.assertEqual(len(srv.events), 1)
                screen.send(b'q')
                screen.read_until(lambda: screen.proc.poll() is not None, timeout=1)


if __name__ == '__main__':
    unittest.main(verbosity=2)
