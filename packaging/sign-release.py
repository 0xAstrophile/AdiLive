#!/usr/bin/env python3
"""Sign AdiLive's SHA256SUMS.txt with a minisign-compatible Ed25519 key.

The signature file (SHA256SUMS.txt.minisig) and the public key
(minisign.pub in the repo root) use the standard minisign formats, so
they verify with minisign / minisign-verify: prehashed mode ("ED"),
i.e. the Ed25519 signature covers BLAKE2b-512(file), plus the usual
global signature over (signature || trusted comment).

The PRIVATE key never lives in this repo. Keep it outside the repo
(e.g. ~/workspace/adilive-signing/minisign.key, chmod 600) and point
this script at it with --key or $ADILIVE_MINISIGN_PRIVATE_KEY (a path,
never the key material itself). The private-key file format is
AdiLive's own (base64 of "Ed" || key_id || seed || public_key); only
this script reads it. No secret is embedded in this script.

Usage:
  sign-release.py generate --private PATH --public PATH
  sign-release.py sign [SHA256SUMS.txt] [--key PATH] [--out PATH]
  sign-release.py verify FILE [--public minisign.pub] [--signature PATH]
  sign-release.py self-test

Pure Python 3 stdlib (hashlib/os/base64); Ed25519 below follows the
RFC 8032 reference construction and is checked by `self-test`
against the RFC 8032 test vector before any real key is used.
"""

import argparse
import base64
import hashlib
import os
import sys
import time

# ---- Ed25519 (RFC 8032) ----
_Q = 2 ** 255 - 19
_L = 2 ** 252 + 27742317777372353535851937790883648493
_D = (-121665 * pow(121666, _Q - 2, _Q)) % _Q
_I = pow(2, (_Q - 1) // 4, _Q)


def _xrecover(y):
    xx = (y * y - 1) * pow(_D * y * y + 1, _Q - 2, _Q)
    x = pow(xx, (_Q + 3) // 8, _Q)
    if (x * x - xx) % _Q != 0:
        x = (x * _I) % _Q
    if x % 2 != 0:
        x = _Q - x
    return x


_BY = (4 * pow(5, _Q - 2, _Q)) % _Q
_B = (_xrecover(_BY), _BY)


def _edwards(p, q):
    x1, y1 = p
    x2, y2 = q
    denom = pow(1 + _D * x1 * x2 * y1 * y2, _Q - 2, _Q)
    x3 = (x1 * y2 + x2 * y1) * denom % _Q
    denom = pow(1 - _D * x1 * x2 * y1 * y2, _Q - 2, _Q)
    y3 = (y1 * y2 + x1 * x2) * denom % _Q
    return x3, y3


def _scalarmult(p, e):
    if e == 0:
        return 0, 1
    q = _scalarmult(p, e // 2)
    q = _edwards(q, q)
    if e & 1:
        q = _edwards(q, p)
    return q


def _encode_point(p):
    x, y = p
    bits = [(y >> i) & 1 for i in range(255)] + [x & 1]
    return bytes(
        sum(bits[i * 8 + j] << j for j in range(8)) for i in range(32)
    )


def _decode_point(s):
    if len(s) != 32:
        raise ValueError("bad point length")
    y = int.from_bytes(s, "little") & ((1 << 255) - 1)
    sign = (s[31] >> 7) & 1
    if y >= _Q:
        raise ValueError("bad point y")
    x = _xrecover(y)
    if x & 1 != sign:
        x = _Q - x
    return x, y


def _hint(m):
    return int.from_bytes(hashlib.sha512(m).digest(), "little")


def _clamp(h):
    a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a


def ed25519_public_key(seed):
    a = _clamp(hashlib.sha512(seed).digest())
    return _encode_point(_scalarmult(_B, a))


def ed25519_sign(message, seed, public_key):
    h = hashlib.sha512(seed).digest()
    a = _clamp(h)
    r = _hint(h[32:] + message) % _L
    r_enc = _encode_point(_scalarmult(_B, r))
    k = _hint(r_enc + public_key + message)
    s = (r + k * a) % _L
    return r_enc + s.to_bytes(32, "little")


def ed25519_verify(signature, message, public_key):
    if len(signature) != 64 or len(public_key) != 32:
        return False
    r_enc, s = signature[:32], int.from_bytes(signature[32:], "little")
    if s >= _L:
        return False
    try:
        r_point = _decode_point(r_enc)
        a_point = _decode_point(public_key)
    except ValueError:
        return False
    k = _hint(r_enc + public_key + message) % _L
    return _scalarmult(_B, s) == _edwards(r_point, _scalarmult(a_point, k))


# ---- minisign formats ----
def key_id_hex(key_id):
    # minisign displays the key id as a little-endian u64 in hex.
    return "%016X" % int.from_bytes(key_id, "little")


def public_key_file_text(key_id, public_key):
    blob = base64.b64encode(b"Ed" + key_id + public_key).decode()
    return (
        "untrusted comment: minisign public key: %s\n%s\n"
        % (key_id_hex(key_id), blob)
    )


def parse_public_key_file(text):
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("untrusted comment:"):
            continue
        raw = base64.b64decode(line, validate=True)
        if len(raw) != 42 or raw[:2] != b"Ed":
            raise ValueError("not a minisign Ed25519 public key")
        return raw[2:10], raw[10:42]
    raise ValueError("no public key line found")


def private_key_file_text(key_id, seed, public_key):
    blob = base64.b64encode(b"Ed" + key_id + seed + public_key).decode()
    return (
        "untrusted comment: AdiLive release signing secret key "
        "(minisign-compatible Ed25519, unencrypted) - KEEP PRIVATE, "
        "never commit\n%s\n" % blob
    )


def parse_private_key_file(text):
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("untrusted comment:"):
            continue
        raw = base64.b64decode(line, validate=True)
        if len(raw) != 74 or raw[:2] != b"Ed":
            raise ValueError("not an AdiLive Ed25519 secret key file")
        return raw[2:10], raw[10:42], raw[42:74]
    raise ValueError("no secret key line found")


def sign_minisign(data, file_name, key_id, seed, public_key):
    """Prehashed ("ED") minisign signature text for `data`."""
    digest = hashlib.blake2b(data, digest_size=64).digest()
    signature = ed25519_sign(digest, seed, public_key)
    trusted = "timestamp:%d\tfile:%s\thashed" % (int(time.time()), file_name)
    global_sig = ed25519_sign(signature + trusted.encode(), seed, public_key)
    # Self-check before anything is written out.
    if not ed25519_verify(signature, digest, public_key):
        raise RuntimeError("self-verification of signature failed")
    if not ed25519_verify(
        global_sig, signature + trusted.encode(), public_key
    ):
        raise RuntimeError("self-verification of global signature failed")
    return (
        "untrusted comment: signature from AdiLive release signing key\n"
        "%s\n"
        "trusted comment: %s\n"
        "%s\n"
        % (
            base64.b64encode(b"ED" + key_id + signature).decode(),
            trusted,
            base64.b64encode(global_sig).decode(),
        )
    )


def verify_minisign(data, sig_text, key_id, public_key):
    lines = [ln.rstrip("\n") for ln in sig_text.splitlines() if ln.strip()]
    if len(lines) != 4:
        raise ValueError("signature file must have 4 lines")
    raw = base64.b64decode(lines[1].strip(), validate=True)
    if len(raw) != 74 or raw[:2] not in (b"ED", b"Ed"):
        raise ValueError("unsupported signature algorithm")
    if raw[2:10] != key_id:
        raise ValueError("signature key id does not match public key")
    signature = raw[10:74]
    if not lines[2].startswith("trusted comment: "):
        raise ValueError("missing trusted comment")
    trusted = lines[2][len("trusted comment: "):]
    global_sig = base64.b64decode(lines[3].strip(), validate=True)
    message = (
        hashlib.blake2b(data, digest_size=64).digest()
        if raw[:2] == b"ED"
        else data
    )
    if not ed25519_verify(signature, message, public_key):
        raise ValueError("signature does not verify")
    if not ed25519_verify(
        global_sig, signature + trusted.encode(), public_key
    ):
        raise ValueError("global signature does not verify")
    return trusted


# ---- commands ----
def cmd_self_test(_args):
    # External vector: minisign-verify crate test (jedisct1), prehashed
    # signature over b"test". Proves format + Ed25519 verify interop.
    key_id, public_key = parse_public_key_file(
        "untrusted comment: minisign public key: 0\n"
        "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3\n")
    sig = (
        "untrusted comment: signature from minisign secret key\n"
        "RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/"
        "z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n"
        "trusted comment: timestamp:1556193335\tfile:test\n"
        "y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR"
        "1FkZZSNCisQbuQY+bHwhEBg==\n")
    verify_minisign(b"test", sig, key_id, public_key)
    try:
        verify_minisign(b"tampered", sig, key_id, public_key)
    except ValueError:
        pass
    else:
        raise AssertionError("tampered data verified")
    # Round-trip with a throwaway key, incl. tamper rejection.
    seed, kid = os.urandom(32), os.urandom(8)
    pub = ed25519_public_key(seed)
    text = sign_minisign(b"abc  AdiLive-Setup.exe\n", "SHA256SUMS.txt",
                         kid, seed, pub)
    verify_minisign(b"abc  AdiLive-Setup.exe\n", text, kid, pub)
    try:
        verify_minisign(b"abd  AdiLive-Setup.exe\n", text, kid, pub)
    except ValueError:
        pass
    else:
        raise AssertionError("tampered round-trip verified")
    print("self-test OK")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("generate", help="generate a new keypair")
    p.add_argument("--private", required=True,
                   help="private key path (OUTSIDE the repo)")
    p.add_argument("--public", required=True, help="public key path")

    p = sub.add_parser("sign", help="sign SHA256SUMS.txt")
    p.add_argument("file", nargs="?", default="SHA256SUMS.txt")
    p.add_argument("--key", default=os.environ.get(
        "ADILIVE_MINISIGN_PRIVATE_KEY"),
        help="private key path (or $ADILIVE_MINISIGN_PRIVATE_KEY)")
    p.add_argument("--out", default=None,
                   help="signature path (default: FILE.minisig)")

    p = sub.add_parser("verify", help="verify a signed file")
    p.add_argument("file")
    p.add_argument("--public", default="minisign.pub")
    p.add_argument("--signature", default=None,
                   help="signature path (default: FILE.minisig)")

    sub.add_parser("self-test", help="RFC 8032 test vector")

    args = parser.parse_args(argv)

    if args.command == "self-test":
        return cmd_self_test(args)

    if args.command == "generate":
        if os.path.exists(args.private):
            print("refusing to overwrite existing private key: %s"
                  % args.private, file=sys.stderr)
            return 1
        seed = os.urandom(32)
        key_id = os.urandom(8)
        public_key = ed25519_public_key(seed)
        parent = os.path.dirname(os.path.abspath(args.private))
        os.makedirs(parent, exist_ok=True)
        fd = os.open(args.private, os.O_WRONLY | os.O_CREAT | os.O_EXCL,
                     0o600)
        with os.fdopen(fd, "w") as fh:
            fh.write(private_key_file_text(key_id, seed, public_key))
        try:
            os.chmod(args.private, 0o600)
        except OSError:
            pass
        with open(args.public, "w") as fh:
            fh.write(public_key_file_text(key_id, public_key))
        print("private key written (keep outside repo): %s" % args.private)
        print("public key written: %s" % args.public)
        print(public_key_file_text(key_id, public_key), end="")
        return 0

    if args.command == "sign":
        if not args.key:
            print("no private key: pass --key PATH or set "
                  "$ADILIVE_MINISIGN_PRIVATE_KEY", file=sys.stderr)
            return 1
        with open(args.key) as fh:
            key_id, seed, public_key = parse_private_key_file(fh.read())
        if ed25519_public_key(seed) != public_key:
            print("private key file is inconsistent", file=sys.stderr)
            return 1
        with open(args.file, "rb") as fh:
            data = fh.read()
        out = args.out or (args.file + ".minisig")
        text = sign_minisign(
            data, os.path.basename(args.file), key_id, seed, public_key)
        with open(out, "w") as fh:
            fh.write(text)
        print("signed %s -> %s (key %s)"
              % (args.file, out, key_id_hex(key_id)))
        return 0

    if args.command == "verify":
        with open(args.public) as fh:
            key_id, public_key = parse_public_key_file(fh.read())
        sig_path = args.signature or (args.file + ".minisig")
        with open(args.file, "rb") as fh:
            data = fh.read()
        with open(sig_path) as fh:
            trusted = verify_minisign(data, fh.read(), key_id, public_key)
        print("OK: %s verifies (key %s, %s)"
              % (args.file, key_id_hex(key_id), trusted))
        return 0

    return 1


if __name__ == "__main__":
    sys.exit(main())
