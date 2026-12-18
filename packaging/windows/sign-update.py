"""Create the publisher-signed manifest consumed by fastframe-update."""
import hashlib
import os
from pathlib import Path
import shutil
import tomllib

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

root = Path(__file__).resolve().parents[2]
version = tomllib.loads((root / 'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
dist = root / 'dist'
name = f'spoty-v{version}-x86_64-pc-windows-msvc-setup.exe'
shutil.copyfile(dist / 'Spoty-Setup-x64.exe', dist / name)
manifest = ''.join(
    f'{hashlib.sha256((dist / item).read_bytes()).hexdigest()}  {item}\n'
    for item in ('Spoty-Setup-x64.exe', name)
).encode('ascii')
key = Ed25519PrivateKey.from_private_bytes(bytes.fromhex(os.environ['SPOTY_UPDATE_SIGNING_KEY']))
public = bytes.fromhex((root / 'assets/update-public-key.hex').read_text().strip())
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat
if key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw) != public:
    raise RuntimeError('The release signing key does not match the application')
(dist / 'checksums.txt').write_bytes(manifest)
(dist / 'checksums.txt.sig').write_bytes(key.sign(manifest))
