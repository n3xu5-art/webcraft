#!/usr/bin/env python3
"""Turns the devices of a Culvert site into WireGuard peers.

    webcraft-cli rows tunnel.webcraft --data tunnel-data export devices | python3 peers.py > peers.conf

What a person typed as their key goes into a server's settings, so nothing gets there that isn't exactly a key and an address: a device that
isn't right is left out and named by its row, and never stops the others.
"""

import base64
import binascii
import csv
import io
import ipaddress
import sys


def key(text):
    """A WireGuard public key: 32 bytes in base64, written the one way there is."""
    raw = base64.b64decode(text, validate=True)
    if len(raw) != 32 or base64.b64encode(raw).decode() != text:
        raise ValueError("not a key")
    return text


def main():
    rows = csv.DictReader(io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8-sig", newline=""))
    for row in rows:
        try:
            # A cell that a spreadsheet would run starts with a mark, which is no part of it.
            public, address = key(row["key"].removeprefix("'")), ipaddress.ip_address(row["address"])
        except (ValueError, binascii.Error):
            print(f"left out: the device in row {row['id']} has no good key or address", file=sys.stderr)
            continue
        print(f"[Peer]\nPublicKey = {public}\nAllowedIPs = {address}/{address.max_prefixlen}\n")


if __name__ == "__main__":
    main()
