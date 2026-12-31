#!/usr/bin/env bash
# Packages needed to build Channel Shelf on Debian and Ubuntu.
set -euo pipefail
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
