import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FIX = ROOT / "fixtures" / "github-release-paiku.json"
PICKER = ROOT / "paiku_release_asset.py"


def run_pick(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(PICKER), str(FIX), *args],
        capture_output=True,
        text=True,
    )


def test_picks_appimage():
    r = run_pick("--want", "amd64", "--suffix", ".AppImage")
    assert r.returncode == 0, r.stderr
    tag, name, url = r.stdout.strip().split("\t")
    assert tag == "0.2.2"
    assert name == "Paiku_0.2.2_amd64.AppImage"
    assert url.endswith(".AppImage")


def test_picks_nsis():
    r = run_pick("--want", "x64-setup", "--suffix", ".exe")
    assert r.returncode == 0, r.stderr
    _, name, _ = r.stdout.strip().split("\t")
    assert name == "Paiku_0.2.2_x64-setup.exe"


def test_missing_asset_fails():
    r = run_pick("--want", "arm64", "--suffix", ".AppImage")
    assert r.returncode != 0


if __name__ == "__main__":
    test_picks_appimage()
    test_picks_nsis()
    test_missing_asset_fails()
    print("ok")
