#!/bin/sh
set -eu
cd "$(dirname "$0")"
exec ./desktop/setup.py uninstall
