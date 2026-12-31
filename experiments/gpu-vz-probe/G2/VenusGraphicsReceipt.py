"""Bind a graphics result to one boot, executable, offline disk and workload."""
import hashlib
import json
from pathlib import Path

from Paths import brew_prefix, checked, clone_record, lab_paths, stopped


def vee_pins(root):
    from Renderer import VeeMoltenVK as vee
    package = vee.library_dir(root).parent
    return {str(package / name): sha for name, sha in vee.PINS.items()}


def vee_sources(root):
    return {*vee_pins(root), str(root / "Renderer/VeeMoltenVK.py"), str(root / "Renderer/VeeMoltenVK.c")}


def provider_environment(root, compiled, route, *, ready=None):
    """Run before signing and again before consuming a boot attempt."""
    vee = compiled.get("vee_mvk", False)
    kk = compiled.get("kosmickrisp", False)
    if route == "solid":
        if kk is not True or vee or compiled.get("timeline"):
            raise ValueError("SOLID requires the KosmicKrisp host receipt")
        import KosmicKrisp
        sdk = Path(compiled["build"]).parent / "macOS"
        for name, sha in KosmicKrisp.SDK.items():
            key = str(sdk / name)
            if compiled["hashes"].get(key) != sha or (ready is not None and ready["artifacts_sha256"].get(key) != sha):
                raise ValueError("SOLID requires the pinned KosmicKrisp SDK")
    if ready is not None and ready.get("vee_mvk", False) is not vee:
        raise ValueError("Vee MoltenVK stage and compile receipt differ")
    if vee is False:
        if "vee_mvk_loaded" in compiled or any("/.build/play/vee-mvk/" in p for p in compiled["hashes"]):
            raise ValueError("Vee MoltenVK inputs without an explicit selection")
        return {}
    from Renderer import VeeMoltenVK
    environment = VeeMoltenVK.environment(root, compiled)
    for key in vee_sources(root):
        if key not in compiled["hashes"] or (ready is not None and
                ready["artifacts_sha256"].get(key) != compiled["hashes"][key]):
            raise ValueError("unbound Vee MoltenVK input: " + key)
    return environment


def renderer_name(environment, raw, hashes, *, egl_retry=False, rejected=False, root=None):
    root = root or Path(__file__).resolve().parent
    manifest = environment.get("VK_DRIVER_FILES")
    search = environment.get("DYLD_LIBRARY_PATH")
    if search == str(root / ".build/play/vee-mvk/lib"):
        from Renderer import VeeMoltenVK
        requested_only = rejected and "G2_VEE_MVK_" not in raw
        if (any(k.startswith(("VK_", "MVK_", "MESA_")) for k in environment) or "G2_VKR_PROVIDER" in raw or
                any(hashes.get(name) != sha for name, sha in vee_pins(root).items()) or
                not (requested_only or VeeMoltenVK.loaded(raw))):
            raise ValueError("unverified Vee MoltenVK render path")
        return "VeeMoltenVK"
    if "G2_VEE_MVK_" in raw or any("/.build/play/vee-mvk/" in p for p in hashes):
        raise ValueError("unexpected Vee MoltenVK evidence")
    marker = "G2_VKR_PROVIDER driver_id=28 import=host_allocation"
    if manifest:
        # The offscreen DRI screen can be retried once using the same Vulkan ICD.
        # Never admit an unknown provider mixed into that trace.
        count = raw.count(marker)
        allowed = (0, 1) if rejected else (1, 2) if egl_retry else (1,)
        if (manifest not in hashes or not manifest.endswith("/libkosmickrisp_icd.json")
                or "DYLD_LIBRARY_PATH" in environment or count != raw.count("G2_VKR_PROVIDER")
                or count not in allowed):
            raise ValueError("unverified KosmicKrisp render path")
        return "KosmicKrisp"
    if "G2_VKR_PROVIDER" in raw or search != str(brew_prefix() / "opt/molten-vk/lib"):
        raise ValueError("unexpected renderer override")
    return "MoltenVK"


def _verify_vee_stage(root, namespace, metadata, hashes, executable):
    # Both receipts must be covered by the already rehashed runtime manifest.
    def bound_receipt(name):
        if name not in hashes or not Path(name).is_relative_to(root / "evidence"):
            raise ValueError("missing Vee MoltenVK receipt binding")
        return json.loads(checked(name).read_text())

    ready = bound_receipt(metadata.get("vee_mvk_readiness"))
    receipt = ready["guest_control_and_compile_receipt"]
    compiled = bound_receipt(receipt)
    artifacts = ready["artifacts_sha256"]
    prefix = "metal-vz-graphics-fex-"
    route = namespace[len(prefix):].rsplit("-", 1)[0] if namespace.startswith(prefix) else None
    bound = vee_sources(root) | {str(root / "VenusGraphicsReceipt.py")}
    if (ready.get("vee_mvk") is not True or ready.get("fex_vk") != route or
            artifacts.get(receipt) != hashes[receipt] or
            artifacts.get(ready["signed_host"]) != hashes[str(executable)] or
            any(key not in hashes or hashes[key] != artifacts.get(key) for key in bound)):
        raise ValueError("inconsistent Vee MoltenVK stage")
    provider_environment(root, compiled, route, ready=ready)


def verify_run(root, namespace, name, profile, extras, *, allow_rejection=False):
    clone_record(root, metal=True, namespace=namespace)
    build, evidence = lab_paths(root, metal=True, namespace=namespace)
    disk = build / "root.ext4"
    stopped(disk)
    attempt = checked(build / "boot-attempt.json")
    metadata = json.loads(attempt.read_text())
    if (metadata["run"], metadata["profile"], metadata["disk"]) != (name, profile, str(disk)):
        raise SystemExit("boot-attempt identity does not match run")
    log = checked(root / "evidence" / (name + ".log"))
    job_file = checked(log.with_suffix(".log.json"))
    job = json.loads(job_file.read_text())
    command = job["command"]
    executable = build / ("CocoaWayGPULab.app/Contents/MacOS/g2-host" if profile == "venus-presentation" else "g2-host")
    expected = [str(executable), "--allow-boot", "--root", str(root), "--image", str(disk)]
    if (len(command) != 13 or command[:6] != expected or command[6] != "--kernel" or command[8] != "--initrd"
            or command[10:] != ["--venus-graphics-lab", "--namespace", namespace]):
        raise SystemExit("supervised command does not match graphics run")
    manifest = checked(evidence / (name + ".sources.json"))
    hashes = json.loads(manifest.read_text())
    required = set(extras) | {"G2/Guest/venus-icd-run.sh", "G2/Guest/venus-graphics-run.sh", "scripts/g2-run.py",
                str(executable), str(build / "icd-inputs.sha256"), str(evidence / "clone.json"), command[7], command[9]}
    if not required <= hashes.keys():
        raise SystemExit("missing signed Host, boot or Guest input binding")
    for filename, expected_sha in hashes.items():
        with checked(root.parent / filename).open("rb") as source:
            if hashlib.file_digest(source, "sha256").hexdigest() != expected_sha:
                raise SystemExit("runtime input changed: " + filename)
    env = metadata["owned_environment"]
    raw = log.read_text(errors="replace")
    rejected = allow_rejection and "CW_PE_FAIL " in raw
    provider = renderer_name(env, raw, hashes, root=root, rejected=rejected,
                             egl_retry=namespace.startswith("metal-vz-graphics-zink-"))
    if provider == "VeeMoltenVK":
        _verify_vee_stage(root, namespace, metadata, hashes, executable)
    elif "vee_mvk_readiness" in metadata:
        raise ValueError("unexpected Vee MoltenVK boot selection")
    if rejected:
        # virglrenderer reports the provider on device creation. A rejected
        # device can attest the ICD request but not the backend in use.
        if not namespace.startswith("metal-vz-graphics-fex-"):
            raise ValueError("not a rejected FEX device")
        job.update(requested_renderer=provider, renderer=None)
    else:
        job["renderer"] = provider
    return log, job_file, manifest, attempt, job
