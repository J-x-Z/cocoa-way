#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SHA=836080dd4b8090372035882116a264053a22ff04
mkdir -p "$ROOT/.build/contract"
curl -fSL --max-time 30 --max-filesize 25165824 \
    "https://codeload.github.com/apple/containerization/tar.gz/$SHA" \
    -o "$ROOT/.build/containerization-src.tar.gz"
curl -fSL --max-time 30 --max-filesize 1048576 \
    "https://raw.githubusercontent.com/apple/containerization/$SHA/Package.resolved" \
    -o "$ROOT/.build/contract/Package.resolved"
