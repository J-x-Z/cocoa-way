# Verify the Developer Preview source

This is a snapshot for **v3.0.0-preview.1**, not a requirement for pull requests.
Use a fresh checkout of that tag or extract the release source archive, not a
later `main`. The [catalog](source-catalog.toml) lists SHA-256 and length for
each tracked file except itself and its [signed evidence](source-catalog.evidence.json).
Selected first-party sources also carry a FileVeil signature in a final comment.
The other files, including third-party dependencies, are listed for integrity
only. Authorship, contribution history and license terms are unchanged.

Use a trusted copy of the [FileVeil verifier](https://github.com/J-x-Z/fileveil/tree/f2d52e1f894733c1c305dd19e32e3533985df06c/tools),
Python 3.11+ and OpenSSL 3. Keep FileVeil outside the source tree. From the
root of this release, point `FILEVEIL` to that checkout and `OPENSSL` to the
OpenSSL 3 executable. The verifier defaults to FileVeil's own project; only
the expected tag and repository are changed here.

```sh
python3 -IBS - "$FILEVEIL/tools/verify-source-tree.py" "$OPENSSL" <<'PY'
import json, runpy, sys
from pathlib import Path
verify = runpy.run_path(sys.argv[1])["verify"]
verify.__globals__.update(RELEASE="v3.0.0-preview.1",
                          REPOSITORY="https://github.com/J-x-Z/cocoa-way")
print(json.dumps(verify(Path.cwd(), "99ea63efccfd0fdbd68e16ed8f03d337f15ec2e4a6a3d64e11d714ea1e542533", sys.argv[2]), indent=2))
PY
```

Look for `verified_within_scope` and confirm the [key](release-key.json)
fingerprint against a source you trust independently. Do not rely on a key
supplied only by an unknown archive. A valid signature binds the listed bytes
to the signing key. It is not an independent timestamp, copyright registration
or protection against copying. A modified tree should not pass as the original
release. When editing a marked file, remove the stale `FVPROV1` footer; no
private key or replacement signature is expected from contributors.
