#!/usr/bin/env python3
"""Sign a radicle-hub login challenge with a Radicle node key via ssh-agent.

v1 login (spec/identity/login.md#v1-login): the browser cannot reach
ssh-agent, so this local step produces the signature. The hub's node key and
user node keys are Ed25519 OpenSSH keys, so ssh-agent signs with them
directly (SSH_AGENTC_SIGN_REQUEST); the hub verifies the raw Ed25519
signature against the did:key.

Usage:
  export SSH_AUTH_SOCK=$(ssh-agent -a /tmp/agent.sock -d & echo $! >/dev/null; echo /tmp/agent.sock)
  ssh-add $RAD_HOME/keys/radicle        # add your node key (empty passphrase)
  rad self --nid                       # your DID
  python3 scripts/sign-challenge.py <did> <message>   # prints base64 signature
"""
import base64
import os
import socket
import struct
import sys


def agent_sign(pubkey_blob: bytes, data: bytes) -> bytes:
    sock_path = os.environ["SSH_AUTH_SOCK"]
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sock_path)

    def send(msg: bytes):
        s.sendall(struct.pack(">I", len(msg)) + msg)

    def recv() -> bytes:
        (n,) = struct.unpack(">I", s.recv(4))
        buf = b""
        while len(buf) < n:
            buf += s.recv(n - len(buf))
        return buf

    # SSH_AGENTC_SIGN_REQUEST = 13
    msg = struct.pack(">B", 13) + struct.pack(">I", len(pubkey_blob)) + pubkey_blob
    msg += struct.pack(">I", len(data)) + data + struct.pack(">I", 0)
    send(msg)
    resp = recv()
    (rtype,) = struct.unpack(">B", resp[:1])
    assert rtype == 14, f"agent refused: {resp!r}"  # SSH_AGENT_SIGN_RESPONSE
    (slen,) = struct.unpack(">I", resp[1:5])
    sigblob = resp[5 : 5 + slen]
    # sigblob = string "ssh-ed25519" + string signature
    (alg_len,) = struct.unpack(">I", sigblob[:4])
    alg = sigblob[4 : 4 + alg_len]
    assert alg == b"ssh-ed25519", alg
    off = 4 + alg_len
    (sig_len,) = struct.unpack(">I", sigblob[off : off + 4])
    return sigblob[off + 4 : off + 4 + sig_len]


def list_keys() -> list[bytes]:
    sock_path = os.environ["SSH_AUTH_SOCK"]
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sock_path)

    def send(msg: bytes):
        s.sendall(struct.pack(">I", len(msg)) + msg)

    def recv() -> bytes:
        (n,) = struct.unpack(">I", s.recv(4))
        buf = b""
        while len(buf) < n:
            buf += s.recv(n - len(buf))
        return buf

    send(struct.pack(">B", 11))  # SSH_AGENTC_REQUEST_IDENTITIES
    resp = recv()
    (nkeys,) = struct.unpack(">I", resp[1:5])
    keys = []
    off = 5
    for _ in range(nkeys):
        (blen,) = struct.unpack(">I", resp[off : off + 4])
        blob = resp[off + 4 : off + 4 + blen]
        off += 4 + blen
        (clen,) = struct.unpack(">I", resp[off : off + 4])
        off += 4 + clen
        keys.append(blob)
    return keys


B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"


def b58decode(s: str) -> bytes:
    n = 0
    for c in s:
        n = n * 58 + B58.index(c)
    raw = n.to_bytes((n.bit_length() + 7) // 8, "big") if n else b""
    pad = len(s) - len(s.lstrip("1"))
    return b"\x00" * pad + raw


def did_to_pubkey_blob(did: str) -> bytes:
    raw = b58decode(did[1:])  # strip multibase 'z'
    assert raw[:2] == b"\xed\x01"
    pub = raw[2:]
    return struct.pack(">I", 11) + b"ssh-ed25519" + struct.pack(">I", len(pub)) + pub


def main():
    did, message = sys.argv[1], sys.argv[2]
    want = did_to_pubkey_blob(did)
    for blob in list_keys():
        if blob == want:
            sig = agent_sign(blob, message.encode())
            print(base64.b64encode(sig).decode())
            return
    sys.exit(f"no ssh-agent key matches {did} (run: ssh-add $RAD_HOME/keys/radicle)")


if __name__ == "__main__":
    main()
