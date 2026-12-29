"""Check repository content and final media binaries without printing sensitive matches."""
import re
import subprocess
import sys
from pathlib import Path

PRIVATE = re.compile(
    rb"-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----"
    rb"|(?:gh[pousr]_|github_pat_)[A-Za-z0-9_]{30,}"
    rb"|(?:\b(?-i:sk-)(?:proj-)?|opencode[-_]|AIza)[A-Za-z0-9_-]{30,}"
    rb"|AKIA[A-Z0-9]{16}"
    rb"|(?:chatgpt[.]com/(?:c|share|codex/tasks)|claude[.]ai/(?:code|chat|share))/[A-Za-z0-9_-]+"
    rb"|(?:codex|claude)-session\s*:"
    rb"|(?:[A-Z]:[/\\]+Users[/\\]+(?!runneradmin[/\\]|runner[/\\]|public[/\\])|/(?:home|Users)/)[\w.-]+[/\\]"
    rb"|GPS[L]atitude|GPS[L]ongitude|com[.]apple[.]quicktime[.]location|Exif\x00\x00",
    re.I,
)
LOCAL = re.compile(
    r"(^|/)(?:\.env[^/]*|auth\.json|credentials?\.\w+|id_rsa|id_ed25519|recent\.json|config\.json)$"
    r"|(^|/)(?:cache|recovery|recordings|proxies|target|\.codex|\.claude|\.agents|projects)/"
    r"|[.](?:pfx|p12|key|pem|mp[34]|m4a|webm|mov|mkv|wav|aac|flac|opus|ogg|pcm|log|pulso|peaks|db|sqlite\d*|srt|ass|exe|dll|pdb|zip)$",
    re.I,
)


def guard(data, label):
    # Compiled adjacent string literals from Booki's clipboard secret detector.
    # Match its exact prefix table only, leaving surrounding content searchable.
    if label == "booki-dock.exe":
        table = b"ghp_gho_github_pat_" + b"xoxb-xoxp-akia" + b"passwordpasswdpwd"
        for prefix in (b"sk-", b"sk-oc_sk_"):
            data = data.replace(prefix + table, b" ")
    wide = re.finditer(rb"(?:[ -~]\x00){12,}", data)
    if PRIVATE.search(data) or (b"\0" in data and any(PRIVATE.search(m[0][::2]) for m in wide)):
        raise SystemExit(f"Review private content in {label} (value withheld)")


def main():
    if len(sys.argv) > 1:
        for name in sys.argv[1:]:
            path = Path(name)
            if not path.is_file() or path.is_symlink() or path.suffix != ".exe":
                raise SystemExit("Expected a compiled Windows executable")
            guard(path.read_bytes(), path.name)
        print("Binary privacy checks passed")
        return
    paths = subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0")[:-1]
    for name in paths:
        path = Path(name)
        if LOCAL.search(name) or path.is_symlink() or not path.is_file():
            raise SystemExit("Local, generated or missing file in repository (name withheld)")
        guard(path.read_bytes(), name)
    guard(subprocess.check_output(["git", "log", "--format=%B"]), "commit messages")
    print(f"Checked {len(paths)} tracked files and available commit messages")


if __name__ == "__main__":
    main()
