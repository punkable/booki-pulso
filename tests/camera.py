"""Check the two compiled Windows images without installing a camera or opening sensors."""
from pathlib import Path
import sys
from publication import guard


def verify(directory):
    camera = (directory / "pulse_camera.dll").read_bytes()
    panel = (directory / "booki-pulse.exe").read_bytes()
    for blob, name in [(camera, "pulse_camera.dll"), (panel, "booki-pulse.exe")]:
        guard(blob, name)
        offset = int.from_bytes(blob[60:64], "little")
        if not blob.startswith(b"MZ") or not blob[offset:].startswith(b"PE\0\0\x64\x86"):
            raise ValueError("Expected a Windows x64 image")
        for mapping in ("OBSVirtualCamVideo", "Patina_Frames"):
            if mapping.encode() in blob or mapping.encode("utf-16le") in blob:
                raise ValueError("Unexpected third-party camera transport")
    if not 0 < len(panel) <= 48 * 1024**2:
        raise ValueError("The build exceeds the Booki updater limit")
    if panel.count(camera) != 1:
        raise ValueError("Missing or stale embedded camera image")
    if b"DllGetClassObject" not in camera or b"MFCreateVirtualCamera" not in panel:
        raise ValueError("Missing camera interface")
    print("Verified the camera bundle and Booki size limit")


if __name__ == "__main__":
    verify(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release"))
