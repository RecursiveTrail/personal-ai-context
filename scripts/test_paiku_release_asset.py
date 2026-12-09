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


CANONICAL_SCRIPTS = "https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/"


def release_install_block() -> str:
    doc = (ROOT.parent / "docs" / "development.md").read_text()
    start = doc.index("<!-- release-install-block:start -->")
    end = doc.index("<!-- release-install-block:end -->")
    return doc[start:end]


def test_release_install_block_is_unpinned():
    block = release_install_block()
    assert "PAIKU_VERSION" not in block
    commands = [
        line.strip()
        for line in block.splitlines()
        if line.strip().startswith(("curl ", "irm "))
    ]
    assert len(commands) == 3, commands
    for cmd in commands:
        url = cmd.split()[2] if cmd.startswith("curl ") else cmd.split()[1]
        assert url.startswith(CANONICAL_SCRIPTS), cmd
        assert cmd.endswith(("| bash", "| iex")), cmd


if __name__ == "__main__":
    test_picks_appimage()
    test_picks_nsis()
    test_missing_asset_fails()
    test_release_install_block_is_unpinned()
    print("ok")
