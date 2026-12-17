"""Small standard-library helper for a jelly extension worker on Linux.

Copy this module into your package. Call serve({"job-id": handler}) from the
service entry. A handler receives the request dictionary and a Job context.
"""
import json
import os
import select
import socket
import socketserver
import threading

MAX_MESSAGE = 1024 * 1024


class Job:
    def __init__(self, connection, output):
        self.connection = connection
        self.output = output

    def cancelled(self):
        ready, _, _ = select.select([self.connection], [], [], 0)
        return bool(ready and not self.connection.recv(1, socket.MSG_PEEK))

    def send(self, message):
        if self.cancelled():
            raise BrokenPipeError("job cancelled")
        data = json.dumps(message, allow_nan=False).encode() + b"\n"
        if len(data) > MAX_MESSAGE:
            raise ValueError("worker message exceeds 1 MiB")
        self.output.write(data)
        self.output.flush()

    def progress(self, percent, message=""):
        if not isinstance(percent, int) or not 0 <= percent <= 100:
            raise ValueError("progress must be an integer from 0 to 100")
        self.send({"type": "progress", "progress": percent, "message": message})


def serve(jobs):
    # systemd owns the socket and passes its listening descriptor to this
    # isolated worker. The worker does not need access to the daemon's home.
    if int(os.environ.get("LISTEN_PID", "0")) != os.getpid() or os.environ.get("LISTEN_FDS") != "1":
        raise RuntimeError("expected one systemd activation socket")
    path = os.environ["JELLY_EXTENSION_SOCKET"]
    os.umask(0o077)
    running = threading.Lock()
    slots = threading.BoundedSemaphore(4)

    class Handler(socketserver.StreamRequestHandler):
        def handle(self):
            self.connection.settimeout(15)
            job = Job(self.connection, self.wfile)
            try:
                raw = self.rfile.readline(MAX_MESSAGE + 1)
                if len(raw) > MAX_MESSAGE or not raw.endswith(b"\n"):
                    raise ValueError("invalid request length")
                request = json.loads(raw)
                if request.get("type") == "health":
                    job.send({"type": "health", "ok": True})
                elif request.get("type") == "run" and request.get("job") in jobs:
                    if not running.acquire(blocking=False):
                        raise ValueError("worker busy")
                    try:
                        result = jobs[request["job"]](request, job)
                        job.send({"type": "result", "result": result})
                    finally:
                        running.release()
                else:
                    raise ValueError("unknown request")
            except (BrokenPipeError, ConnectionResetError):
                return
            except Exception as error:
                try:
                    job.send({"type": "error", "error": str(error)})
                except OSError:
                    pass

    class Server(socketserver.ThreadingUnixStreamServer):
        daemon_threads = True

        def process_request(self, request, client_address):
            if not slots.acquire(blocking=False):
                self.shutdown_request(request)
                return
            super().process_request(request, client_address)

        def process_request_thread(self, request, client_address):
            try:
                super().process_request_thread(request, client_address)
            finally:
                slots.release()

    with Server(path, Handler, bind_and_activate=False) as server:
        server.socket.close()
        server.socket = socket.socket(fileno=3)
        server.serve_forever()


def hello(request, job):
    job.progress(50, "Preparing greeting")
    return {"message": "Hello Jelly", "jelly": request["jelly"]}


if __name__ == "__main__":
    serve({"example-job": hello})