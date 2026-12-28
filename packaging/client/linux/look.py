#!/usr/bin/env python3
"""
Look at an X server: wait for a window of a class, and keep a picture of the
screen as a PNG.

    look.py <display number> <class> <picture> [<seconds to wait>]

It speaks the protocol of X11 itself. The programs that could do it bring
libraries the client needs, and would hide that a package forgot one.
"""

import socket
import struct
import sys
import time
import zlib

QUERY_TREE, GET_ATTRIBUTES, GET_GEOMETRY, GET_PROPERTY, GET_IMAGE = 15, 3, 14, 20, 73
WM_CLASS = 67
VIEWABLE = 2
# A window that was drawn has more colours than an empty one.
COLOURS = 50


class Server:
    def __init__(self, display):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(f"/tmp/.X11-unix/X{display}")
        self.socket.sendall(struct.pack("<BxHHHH2x", ord("l"), 11, 0, 0, 0))
        accepted, _, _, length = struct.unpack("<BxHHH", self.read(8))
        setup = self.read(4 * length)
        if accepted != 1:
            raise ConnectionError(f"the X server refused: {setup!r}")
        vendor, formats = struct.unpack_from("<H", setup, 16)[0], setup[21]
        screen = 32 + (vendor + 3) // 4 * 4 + 8 * formats
        self.root = struct.unpack_from("<I", setup, screen)[0]
        self.size = struct.unpack_from("<HH", setup, screen + 20)

    def read(self, length):
        data = bytearray()
        while len(data) < length:
            part = self.socket.recv(length - len(data))
            if not part:
                raise ConnectionError("the X server is gone")
            data += part
        return bytes(data)

    def ask(self, request, detail, body):
        """The answer to a request, or None for an error, as when a window is gone."""
        self.socket.sendall(struct.pack("<BBH", request, detail, 1 + len(body) // 4) + body)
        answer = self.read(32)
        while answer[0] > 1:
            # An event, which every client gets when the keyboard changes.
            answer = self.read(32)
        if answer[0] == 0:
            return None
        return answer + self.read(4 * struct.unpack_from("<I", answer, 4)[0])

    def windows(self, window):
        """All windows below this one."""
        tree = self.ask(QUERY_TREE, 0, struct.pack("<I", window))
        for child in struct.unpack_from(f"<{struct.unpack_from('<H', tree, 16)[0]}I", tree, 32) if tree else ():
            yield child
            yield from self.windows(child)

    def class_of(self, window):
        answer = self.ask(GET_PROPERTY, 0, struct.pack("<IIIII", window, WM_CLASS, 0, 0, 64))
        if not answer:
            return []
        length = struct.unpack_from("<I", answer, 16)[0]
        return answer[32 : 32 + length].decode("latin-1").rstrip("\0").split("\0")

    def find(self, name):
        """The first window of the class that is shown: its place and size."""
        for window in self.windows(self.root):
            if name not in self.class_of(window):
                continue
            attributes = self.ask(GET_ATTRIBUTES, 0, struct.pack("<I", window))
            geometry = self.ask(GET_GEOMETRY, 0, struct.pack("<I", window))
            if attributes and geometry and attributes[26] == VIEWABLE:
                return struct.unpack_from("<hhHH", geometry, 12)
        return None

    def picture(self):
        """The screen as rows of RGB."""
        width, height = self.size
        answer = self.ask(GET_IMAGE, 2, struct.pack("<IhhHHI", self.root, 0, 0, width, height, 0xFFFFFFFF))
        pixels = answer[32 : 32 + 4 * width * height]
        rgb = bytearray(3 * width * height)
        rgb[0::3], rgb[1::3], rgb[2::3] = pixels[2::4], pixels[1::4], pixels[0::4]
        return [bytes(rgb[3 * width * row : 3 * width * (row + 1)]) for row in range(height)]


def colours_in(rows, place):
    x, y, width, height = place
    left, top = max(x, 0), max(y, 0)
    seen = set()
    for row in rows[top : y + height]:
        part = row[3 * left : 3 * (x + width)]
        seen.update(zip(part[0::3], part[1::3], part[2::3]))
    return len(seen)


def png(rows, width):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", width, len(rows), 8, 2, 0, 0, 0)
    body = zlib.compress(b"".join(b"\0" + row for row in rows))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", body) + chunk(b"IEND", b"")


def main():
    display, name, picture = sys.argv[1:4]
    until = time.monotonic() + float(sys.argv[4] if len(sys.argv) > 4 else 60)
    server = Server(display)
    place, colours, rows = None, 0, server.picture()
    while colours < COLOURS and time.monotonic() < until:
        time.sleep(1)
        place, rows = server.find(name), server.picture()
        colours = colours_in(rows, place) if place else 0
    with open(picture, "wb") as file:
        file.write(png(rows, server.size[0]))
    if not place:
        sys.exit(f"no window of the class {name} is shown")
    print(f"a window of the class {name} at {place}, {colours} colours, in {picture}")
    if colours < COLOURS:
        sys.exit("it is empty")


if __name__ == "__main__":
    main()
