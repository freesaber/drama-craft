"""DramaCraft v3 generic Blender shot assembler & renderer.

Designed primarily for Blender 3.6 LTS (also keeps forward compatibility checks
for 4.x engine enums). Reads all parameters strictly from --job <job.json> so
no untrusted text is interpolated into Python code.

Modes:
  - assemble  : link/append scene + cast + camera + motion + lipsync, pack & save .blend
  - render    : assemble and render animation (MP4 or PNG sequence)
  - thumbnail : render a single representative PNG frame
"""

import json
import math
import os
import runpy
import sys
from pathlib import Path

import bpy
from mathutils import Vector


def parse_job_path():
    argv = sys.argv
    if "--" not in argv:
        raise SystemExit("Missing '-- --job <job.json>' arguments")
    tail = argv[argv.index("--") + 1 :]
    if "--job" not in tail:
        raise SystemExit("Missing --job <job.json>")
    idx = tail.index("--job")
    if idx + 1 >= len(tail):
        raise SystemExit("--job requires a file path")
    return Path(tail[idx + 1]).resolve()


def resolve_path(raw_path, job_dir):
    if not raw_path:
        return None
    p = Path(raw_path)
    if p.is_absolute():
        return p
    return (job_dir / p).resolve()


def clear_scene_if_needed(scene_file):
    if scene_file and scene_file.is_file():
        bpy.ops.wm.open_mainfile(filepath=str(scene_file))
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)


def import_cast_asset(member, job_dir):
    src = resolve_path(member.get("file"), job_dir)
    if not src or not src.is_file():
        print(f"WARN: cast asset missing: {member.get('file')}", flush=True)
        return []
    fmt = (member.get("format") or src.suffix.lstrip(".")).lower()
    before = set(bpy.data.objects)

    if fmt == "blend":
        with bpy.data.libraries.load(str(src), link=False) as (data_from, data_to):
            data_to.objects = list(data_from.objects)
        target_col = bpy.context.scene.collection
        for obj in data_to.objects:
            if obj is not None and obj.name not in target_col.objects:
                target_col.objects.link(obj)
    elif fmt in ("glb", "gltf"):
        bpy.ops.import_scene.gltf(filepath=str(src))
    elif fmt == "fbx":
        bpy.ops.import_scene.fbx(filepath=str(src))
    elif fmt == "obj":
        if hasattr(bpy.ops.wm, "obj_import"):
            bpy.ops.wm.obj_import(filepath=str(src))
        else:
            bpy.ops.import_scene.obj(filepath=str(src))

    created = [obj for obj in bpy.data.objects if obj not in before]
    roots = [obj for obj in created if obj.parent is None]
    pos = member.get("position") or [0.0, 0.0, 0.0]
    rot = member.get("rotationDeg") or [0.0, 0.0, 0.0]
    scl = member.get("scale") or [1.0, 1.0, 1.0]
    visible = bool(member.get("visible", True))

    for obj in roots:
        obj.location = Vector((float(pos[0]), float(pos[1]), float(pos[2])))
        obj.rotation_euler = (
            math.radians(float(rot[0])),
            math.radians(float(rot[1])),
            math.radians(float(rot[2])),
        )
        obj.scale = Vector((float(scl[0]), float(scl[1]), float(scl[2])))
    for obj in created:
        obj.hide_render = not visible
        obj.hide_viewport = not visible

    # Optional BVH motion import
    motion_path = resolve_path(member.get("motionFile"), job_dir)
    if motion_path and motion_path.is_file() and motion_path.suffix.lower() == ".bvh":
        bpy.ops.import_anim.bvh(filepath=str(motion_path))

    return created


def apply_lipsync_to_objects(objects, member, lines, job_dir, fps):
    rig = member.get("rig") or {}
    mouth_control = (rig.get("mouthControl") or "").lower()
    mouth_target = rig.get("mouthTarget") or ""
    if not mouth_control or not mouth_target:
        return

    char_id = member.get("assetId")
    relevant = [l for l in lines if l.get("characterId") == char_id and l.get("lipSyncFile")]
    if not relevant:
        return

    for line in relevant:
        ls_path = resolve_path(line.get("lipSyncFile"), job_dir)
        if not ls_path or not ls_path.is_file():
            continue
        data = json.loads(ls_path.read_text(encoding="utf-8"))
        offset_frames = int(round(float(line.get("startOffsetSec", 0.0)) * fps))
        for item in data.get("frames", []):
            frame = offset_frames + int(item.get("frame", 1))
            val = max(0.0, min(1.0, float(item.get("open", 0.0))))
            if mouth_control == "shape_key":
                for obj in objects:
                    sk = getattr(obj.data, "shape_keys", None)
                    if sk and mouth_target in sk.key_blocks:
                        kb = sk.key_blocks[mouth_target]
                        kb.value = val
                        kb.keyframe_insert(data_path="value", frame=frame)
            elif mouth_control == "jaw_bone":
                for obj in objects:
                    if obj.type == "ARMATURE" and obj.pose and mouth_target in obj.pose.bones:
                        bone = obj.pose.bones[mouth_target]
                        bone.rotation_mode = "XYZ"
                        bone.rotation_euler[0] = math.radians(val * 22.0)
                        bone.keyframe_insert(data_path="rotation_euler", index=0, frame=frame)


def look_at(obj, target):
    direction = Vector(target) - obj.location
    if direction.length < 1e-6:
        return
    obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()


def configure_camera(scene, cam_spec, frame_start, frame_end):
    preset = (cam_spec.get("presetName") or "").strip()
    cam_obj = bpy.data.objects.get(preset) if preset else None
    if cam_obj is not None and cam_obj.type == "CAMERA":
        scene.camera = cam_obj
    else:
        cam_data = bpy.data.cameras.new(name="DC_Camera")
        cam_obj = bpy.data.objects.new(name="DC_Camera", object_data=cam_data)
        scene.collection.objects.link(cam_obj)
        scene.camera = cam_obj

    pos = cam_spec.get("position") or [0.0, -3.5, 1.55]
    target = cam_spec.get("target") or [0.0, 0.0, 1.35]
    cam_obj.data.lens = float(cam_spec.get("lensMm", 50.0))
    cam_obj.location = Vector((float(pos[0]), float(pos[1]), float(pos[2])))
    look_at(cam_obj, (float(target[0]), float(target[1]), float(target[2])))

    move = cam_spec.get("moveSpec") or None
    if move and (move.get("type") or "static") != "static":
        cam_obj.keyframe_insert(data_path="location", frame=frame_start)
        cam_obj.keyframe_insert(data_path="rotation_euler", frame=frame_start)
        end_pos = move.get("endPosition") or pos
        end_target = move.get("endTarget") or target
        cam_obj.location = Vector((float(end_pos[0]), float(end_pos[1]), float(end_pos[2])))
        look_at(cam_obj, (float(end_target[0]), float(end_target[1]), float(end_target[2])))
        cam_obj.keyframe_insert(data_path="location", frame=frame_end)
        cam_obj.keyframe_insert(data_path="rotation_euler", frame=frame_end)


def select_engine(scene, requested):
    req = (requested or "workbench").lower()
    available = {item.identifier for item in scene.render.bl_rna.properties["engine"].enum_items}
    if req == "cycles" and "CYCLES" in available:
        scene.render.engine = "CYCLES"
        return "CYCLES"
    if req == "eevee":
        if "BLENDER_EEVEE" in available:
            scene.render.engine = "BLENDER_EEVEE"
            return "BLENDER_EEVEE"
        if "BLENDER_EEVEE_NEXT" in available:
            scene.render.engine = "BLENDER_EEVEE_NEXT"
            return "BLENDER_EEVEE_NEXT"
    if "BLENDER_WORKBENCH" in available:
        scene.render.engine = "BLENDER_WORKBENCH"
        return "BLENDER_WORKBENCH"
    fallback = sorted(available)[0]
    scene.render.engine = fallback
    return fallback


def configure_render(scene, job):
    fps = max(1, int(job.get("fps", 24)))
    frame_start = max(1, int(job.get("frameStart", 1)))
    frame_end = max(frame_start, int(job.get("frameEnd", frame_start)))
    scene.render.fps = fps
    scene.render.fps_base = 1.0
    scene.frame_start = frame_start
    scene.frame_end = frame_end
    scene.render.resolution_x = max(160, int(job.get("width", 640)))
    scene.render.resolution_y = max(90, int(job.get("height", 360)))
    scene.render.resolution_percentage = 100

    active = select_engine(scene, job.get("engine", "workbench"))
    samples = max(1, int(job.get("samples", 16)))
    if active == "CYCLES":
        scene.cycles.samples = samples
        scene.cycles.use_denoising = True
        try:
            prefs = bpy.context.preferences.addons["cycles"].preferences
            prefs.refresh_devices()
            gpu_found = False
            for dev_type in ("OPTIX", "CUDA"):
                try:
                    prefs.compute_device_type = dev_type
                    for d in prefs.devices:
                        if d.type == dev_type:
                            d.use = True
                            gpu_found = True
                    if gpu_found:
                        scene.cycles.device = "GPU"
                        break
                except Exception:
                    continue
            if not gpu_found:
                scene.cycles.device = "CPU"
        except Exception:
            scene.cycles.device = "CPU"
    elif active in ("BLENDER_EEVEE", "BLENDER_EEVEE_NEXT"):
        if hasattr(scene, "eevee"):
            scene.eevee.taa_render_samples = samples
    elif active == "BLENDER_WORKBENCH":
        if hasattr(scene, "display"):
            scene.display.shading.light = "STUDIO"
            scene.display.shading.color_type = "MATERIAL"


def configure_output(scene, out_path, output_mode, mode):
    out_path.parent.mkdir(parents=True, exist_ok=True)
    if mode == "thumbnail":
        scene.render.image_settings.file_format = "PNG"
        scene.render.filepath = str(out_path)
    elif output_mode == "png_sequence":
        scene.render.image_settings.file_format = "PNG"
        scene.render.filepath = str(out_path)
    else:
        scene.render.image_settings.file_format = "FFMPEG"
        scene.render.ffmpeg.format = "MPEG4"
        scene.render.ffmpeg.codec = "H264"
        scene.render.ffmpeg.constant_rate_factor = "HIGH"
        scene.render.ffmpeg.ffmpeg_preset = "GOOD"
        scene.render.ffmpeg.audio_codec = "NONE"
        scene.render.filepath = str(out_path)


def register_progress_handler(frame_start, frame_end):
    total = max(1, frame_end - frame_start + 1)

    def _on_post(scene, _depsgraph=None):
        current = int(scene.frame_current) - frame_start + 1
        payload = json.dumps({"frame": max(0, min(total, current)), "total": total})
        print(f"@@DC_PROGRESS {payload}", flush=True)

    bpy.app.handlers.render_post.append(_on_post)


def main():
    job_path = parse_job_path()
    job_dir = job_path.parent
    job = json.loads(job_path.read_text(encoding="utf-8"))

    scene_file = resolve_path(job.get("sceneFile"), job_dir)
    clear_scene_if_needed(scene_file)
    scene = bpy.context.scene

    for member in job.get("cast", []):
        objs = import_cast_asset(member, job_dir)
        apply_lipsync_to_objects(
            objs,
            member,
            job.get("lines", []),
            job_dir,
            max(1, int(job.get("fps", 24))),
        )

    configure_render(scene, job)
    configure_camera(scene, job.get("camera") or {}, scene.frame_start, scene.frame_end)

    custom_script = resolve_path(job.get("customScript"), job_dir)
    if custom_script and custom_script.is_file():
        ns = runpy.run_path(str(custom_script))
        hook = ns.get("apply_shot")
        if callable(hook):
            hook(scene, job)

    mode = (job.get("mode") or "render").lower()
    if mode == "assemble":
        out_blend = resolve_path(job.get("assembleBlendOut") or job.get("outputPath"), job_dir)
        out_blend.parent.mkdir(parents=True, exist_ok=True)
        try:
            bpy.ops.file.pack_all()
        except Exception as exc:
            print(f"WARN: pack_all skipped: {exc}", flush=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(out_blend))
        print(f"ASSEMBLED: {out_blend}", flush=True)
        return

    out_path = resolve_path(job.get("outputPath"), job_dir)
    output_mode = (job.get("outputMode") or "mp4").lower()
    configure_output(scene, out_path, output_mode, mode)
    register_progress_handler(scene.frame_start, scene.frame_end)

    if mode == "thumbnail":
        scene.frame_set(scene.frame_start)
        bpy.ops.render.render(write_still=True)
    else:
        bpy.ops.render.render(animation=True)
    print(f"RENDERED: {out_path}", flush=True)


if __name__ == "__main__":
    main()
