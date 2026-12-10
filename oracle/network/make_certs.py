#!/usr/bin/env python3
"""Writes the fixed test certificates of crates/qtcompat/tests/data/tls.

Run once; the files are committed. Dates are fixed so the expired and
not-yet-valid cases stay that way (until 2090).
"""
import datetime as dt, os, sys
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID

out = sys.argv[1]
def key():
    return ec.generate_private_key(ec.SECP256R1())
def save(name, cert, k):
    open(os.path.join(out, name + ".crt"), "wb").write(cert.public_bytes(serialization.Encoding.PEM))
    open(os.path.join(out, name + ".key"), "wb").write(k.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
def d(y): return dt.datetime(y, 1, 1, tzinfo=dt.timezone.utc)
def ca(name):
    k = key()
    n = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, name)])
    c = (x509.CertificateBuilder().subject_name(n).issuer_name(n).public_key(k.public_key())
         .serial_number(x509.random_serial_number()).not_valid_before(d(2025)).not_valid_after(d(2090))
         .add_extension(x509.BasicConstraints(ca=True, path_length=None), True)
         .add_extension(x509.KeyUsage(False, False, False, False, False, True, True, False, False), True)
         .sign(k, hashes.SHA256()))
    return c, k
def leaf(name, issuer, issuer_key, sans, start, end):
    k = key()
    b = (x509.CertificateBuilder()
         .subject_name(x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, sans[0])]))
         .issuer_name(issuer.subject if issuer else x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, sans[0])]))
         .public_key(k.public_key()).serial_number(x509.random_serial_number())
         .not_valid_before(d(start)).not_valid_after(d(end))
         .add_extension(x509.SubjectAlternativeName([x509.DNSName(s) for s in sans]), False)
         .add_extension(x509.ExtendedKeyUsage([x509.oid.ExtendedKeyUsageOID.SERVER_AUTH]), False))
    c = b.sign(issuer_key if issuer else k, hashes.SHA256())
    save(name, c, k)
    return c
trusted, trusted_key = ca("Caspar Test Trusted CA")
save("trusted-ca", trusted, trusted_key)
untrusted, untrusted_key = ca("Caspar Test Untrusted CA")
save("untrusted-ca", untrusted, untrusted_key)
leaf("good", trusted, trusted_key, ["localhost"], 2025, 2090)
leaf("expired", trusted, trusted_key, ["localhost"], 2020, 2021)
leaf("not-yet-valid", trusted, trusted_key, ["localhost"], 2089, 2090)
leaf("wrong-host", trusted, trusted_key, ["example.org"], 2025, 2090)
leaf("self-signed", None, None, ["localhost"], 2025, 2090)
c = leaf("untrusted", untrusted, untrusted_key, ["localhost"], 2025, 2090)
leaf("untrusted-expired", untrusted, untrusted_key, ["localhost"], 2020, 2021)
# The same leaf, sent with its (untrusted) root.
open(os.path.join(out, "untrusted-chain.crt"), "wb").write(
    c.public_bytes(serialization.Encoding.PEM) + untrusted.public_bytes(serialization.Encoding.PEM))
