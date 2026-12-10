"""A virtual mouse for a wlroots compositor (sway), for the drag-and-drop
check (work item 419).

wtype has no mouse, wlrctl can click but not hold a button, and ydotool needs
/dev/uinput. This speaks the Wayland wire protocol itself (no library) and
creates one `zwlr_virtual_pointer_v1`: while it lives the seat has a pointer,
so clients get `wl_pointer` and can start drags.

    with VirtualPointer(1600, 1000) as p:
        p.move(100, 200); p.press(); p.glide(800, 200); p.release()

Positions are in the output layout's pixels.
"""
import os
import socket
import struct
import time

BTN_LEFT = 0x110


def _string(s):
    data = s.encode() + b"\0"
    pad = (4 - len(data) % 4) % 4
    return struct.pack("<I", len(data)) + data + b"\0" * pad


class VirtualPointer:
    def __init__(self, width, height):
        self.width, self.height = width, height
        path = os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ.get("WAYLAND_DISPLAY", "wayland-0"))
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(path)
        self.buf = b""
        self.next_id = 2
        registry = self._new_id()
        self._send(1, 1, struct.pack("<I", registry))  # wl_display.get_registry
        globals_ = self._roundtrip(registry)
        manager = next((g for g in globals_ if g[1] == "zwlr_virtual_pointer_manager_v1"), None)
        if manager is None:
            raise RuntimeError("the compositor has no zwlr_virtual_pointer_manager_v1")
        self.manager = self._new_id()
        name, iface, version = manager
        self._send(registry, 0, struct.pack("<I", name) + _string(iface)
                   + struct.pack("<II", min(version, 1), self.manager))  # wl_registry.bind
        self.pointer = self._new_id()
        # create_virtual_pointer(seat: null = the default seat, id)
        self._send(self.manager, 0, struct.pack("<II", 0, self.pointer))
        self._roundtrip(registry)
        self.x = self.y = 0
        self.t0 = time.monotonic()

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def close(self):
        try:
            self._send(self.pointer, 8, b"")  # destroy
            self.sock.close()
        except OSError:
            pass

    def _new_id(self):
        self.next_id += 1
        return self.next_id - 1

    def _send(self, obj, opcode, args):
        size = 8 + len(args)
        self.sock.sendall(struct.pack("<II", obj, (size << 16) | opcode) + args)

    def _roundtrip(self, registry):
        """wl_display.sync and wait for it; returns the registry's globals seen."""
        callback = self._new_id()
        self._send(1, 0, struct.pack("<I", callback))
        found = []
        while True:
            while len(self.buf) < 8:
                chunk = self.sock.recv(65536)
                if not chunk:
                    raise RuntimeError("the compositor closed the connection")
                self.buf += chunk
            obj, word = struct.unpack_from("<II", self.buf)
            size, opcode = word >> 16, word & 0xFFFF
            while len(self.buf) < size:
                self.buf += self.sock.recv(65536)
            body, self.buf = self.buf[8:size], self.buf[size:]
            if obj == 1 and opcode == 0:  # wl_display.error
                _, code = struct.unpack_from("<II", body)
                (n,) = struct.unpack_from("<I", body, 8)
                raise RuntimeError(f"Wayland error {code}: {body[12:12 + n - 1].decode()}")
            if obj == registry and opcode == 0:  # global(name, interface, version)
                name, n = struct.unpack_from("<II", body)
                iface = body[8:8 + n - 1].decode()
                off = 8 + n + (4 - n % 4) % 4
                (version,) = struct.unpack_from("<I", body, off)
                found.append((name, iface, version))
            if obj == callback and opcode == 0:
                return found

    def _ms(self):
        return int((time.monotonic() - self.t0) * 1000) & 0xFFFFFFFF

    def _frame(self):
        self._send(self.pointer, 4, b"")

    def move(self, x, y):
        """Puts the pointer at (x, y) at once."""
        self.x, self.y = x, y
        self._send(self.pointer, 1, struct.pack("<IIIII", self._ms(), max(0, int(x)), max(0, int(y)),
                                                self.width, self.height))
        self._frame()

    def glide(self, x, y, steps=25, pause=0.02):
        """Moves there in steps, as a hand does (drags need motion)."""
        x0, y0 = self.x, self.y
        for i in range(1, steps + 1):
            self.move(x0 + (x - x0) * i / steps, y0 + (y - y0) * i / steps)
            time.sleep(pause)

    def press(self, button=BTN_LEFT):
        self._send(self.pointer, 2, struct.pack("<III", self._ms(), button, 1))
        self._frame()

    def release(self, button=BTN_LEFT):
        self._send(self.pointer, 2, struct.pack("<III", self._ms(), button, 0))
        self._frame()

    def click(self, button=BTN_LEFT):
        self.press(button)
        time.sleep(0.05)
        self.release(button)

    def drag(self, start, end, hold=0.3, steps=40):
        """Press at start, move a little to start the drag, glide to end, let go."""
        self.move(*start)
        time.sleep(0.2)
        self.press()
        time.sleep(hold)
        self.glide(start[0] + 12, start[1] + 6, steps=6, pause=0.05)
        self.glide(*end, steps=steps, pause=0.03)
        time.sleep(0.5)
        self.glide(end[0] + 2, end[1] + 1, steps=2, pause=0.1)
        time.sleep(0.5)
        self.release()
        time.sleep(1)
