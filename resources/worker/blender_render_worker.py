"""Generic remote Blender 3.6 LTS render worker (FastAPI).

Run this inside ANY manually booted GPU instance (AutoDL / RunPod / vast.ai / local RTX PC)
so DramaCraft can submit render bundles over HTTP instead of uploading manually:

  pip install fastapi uvicorn python-multipart
  export DC_WORKER_TOKEN="your-secret-token"
  export BLENDER_BIN="blender"
  uvicorn blender_render_worker:app --host 0.0.0.0 --port 8080

Endpoints:
  POST /submit               multipart: bundle=<zip>, job=<json>, task_id=<id>
  GET  /result/{task_id}     returns status, progress_frame, progress_total, elapsed_ms, result_url
  GET  /files/{task_id}.mp4  downloads the rendered MP4
"""

import json
import os
import shutil
import subprocess
import threading
import time
import zipfile
from pathlib import Path

from fastapi import FastAPI, File, Form, Header, HTTPException, UploadFile
from fastapi.responses import FileResponse

WORK_ROOT = Path(os.environ.get("DC_WORKER_DIR", "./dc_render_jobs")).resolve()
BLENDER_BIN = os.environ.get("BLENDER_BIN", "blender")
WORKER_TOKEN = os.environ.get("DC_WORKER_TOKEN", "").strip()

WORK_ROOT.mkdir(parents=True, exist_ok=True)
app = FastAPI(title="DramaCraft Blender Render Worker")
_LOCK = threading.Lock()
_TASKS: dict[str, dict] = {}


def _check_auth(authorization: str | None):
    if not WORKER_TOKEN:
        return
    expected = WORKER_TOKEN if WORKER_TOKEN.lower().startswith("bearer ") else f"Bearer {WORKER_TOKEN}"
    if (authorization or "").strip() != expected:
        raise HTTPException(status_code=401, detail="Invalid Authorization header")


def _run_job(task_id: str, job_dir: Path):
    started = time.time()
    with _LOCK:
        _TASKS[task_id]["status"] = "running"

    job_path = job_dir / "job.json"
    script_path = job_dir / "build_shot.py"
    job = json.loads(job_path.read_text(encoding="utf-8"))
    engine = (job.get("engine") or "cycles").lower()
    cmd = [
        BLENDER_BIN,
        "--background",
        "--python-exit-code",
        "1",
        "--python",
        str(script_path),
        "--",
        "--job",
        str(job_path),
    ]
    if engine == "eevee" and shutil.which("xvfb-run"):
        cmd = ["xvfb-run", "-a", *cmd]

    log_path = job_dir / "render.log"
    try:
        with log_path.open("w", encoding="utf-8") as log:
            proc = subprocess.Popen(
                cmd,
                cwd=str(job_dir),
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
            )
            assert proc.stdout is not None
            for line in proc.stdout:
                log.write(line)
                log.flush()
                if line.startswith("@@DC_PROGRESS "):
                    try:
                        payload = json.loads(line[len("@@DC_PROGRESS ") :].strip())
                        with _LOCK:
                            _TASKS[task_id]["progress_frame"] = int(payload.get("frame", 0))
                            _TASKS[task_id]["progress_total"] = int(payload.get("total", 0))
                    except Exception:
                        pass
            rc = proc.wait()

        elapsed_ms = int((time.time() - started) * 1000)
        if rc != 0:
            with _LOCK:
                _TASKS[task_id]["status"] = "failed"
                _TASKS[task_id]["elapsed_ms"] = elapsed_ms
                _TASKS[task_id]["error"] = f"Blender exited with code {rc}"
            return

        out_dir = job_dir / "out"
        mp4_files = sorted(out_dir.rglob("*.mp4"))
        if mp4_files:
            final_file = mp4_files[0]
        else:
            frames = sorted(out_dir.rglob("*.png"))
            if not frames:
                raise RuntimeError("No MP4 or PNG sequence found in out/")
            final_file = out_dir / f"{task_id}.mp4"
            fps = str(max(1, int(job.get("fps", 24))))
            frame_dir = frames[0].parent
            subprocess.check_call(
                [
                    "ffmpeg",
                    "-y",
                    "-framerate",
                    fps,
                    "-i",
                    str(frame_dir / "frame_%04d.png"),
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-crf",
                    "18",
                    str(final_file),
                ]
            )

        with _LOCK:
            _TASKS[task_id]["status"] = "completed"
            _TASKS[task_id]["elapsed_ms"] = elapsed_ms
            _TASKS[task_id]["file"] = str(final_file)
            _TASKS[task_id]["result_url"] = f"/files/{task_id}.mp4"
    except Exception as exc:
        with _LOCK:
            _TASKS[task_id]["status"] = "failed"
            _TASKS[task_id]["elapsed_ms"] = int((time.time() - started) * 1000)
            _TASKS[task_id]["error"] = str(exc)


@app.post("/submit")
async def submit(
    bundle: UploadFile = File(...),
    job: str = Form("{}"),
    task_id: str = Form(...),
    authorization: str | None = Header(default=None),
):
    _check_auth(authorization)
    safe_id = "".join(c for c in task_id if c.isalnum() or c in "-_")
    if not safe_id:
        raise HTTPException(status_code=400, detail="Invalid task_id")
    job_dir = WORK_ROOT / safe_id
    if job_dir.exists():
        shutil.rmtree(job_dir)
    job_dir.mkdir(parents=True)
    zip_path = job_dir / "bundle.zip"
    zip_path.write_bytes(await bundle.read())
    with zipfile.ZipFile(zip_path, "r") as zf:
        for member in zf.infolist():
            target = (job_dir / member.filename).resolve()
            if not str(target).startswith(str(job_dir.resolve())):
                raise HTTPException(status_code=400, detail="Unsafe path in zip")
        zf.extractall(job_dir)
    if not (job_dir / "job.json").is_file() and job:
        (job_dir / "job.json").write_text(job, encoding="utf-8")

    with _LOCK:
        _TASKS[safe_id] = {
            "task_id": safe_id,
            "status": "queued",
            "progress_frame": 0,
            "progress_total": 0,
            "elapsed_ms": None,
            "result_url": None,
            "error": None,
        }
    threading.Thread(target=_run_job, args=(safe_id, job_dir), daemon=True).start()
    return {"code": "success", "data": {"task_id": safe_id, "status": "queued"}}


@app.get("/result/{task_id}")
def result(task_id: str, authorization: str | None = Header(default=None)):
    _check_auth(authorization)
    with _LOCK:
        info = _TASKS.get(task_id)
    if not info:
        raise HTTPException(status_code=404, detail="Task not found")
    return {"code": "success", "data": info}


@app.get("/files/{task_id}.mp4")
def download(task_id: str, authorization: str | None = Header(default=None)):
    _check_auth(authorization)
    with _LOCK:
        info = _TASKS.get(task_id)
    if not info or not info.get("file"):
        raise HTTPException(status_code=404, detail="File not ready")
    return FileResponse(info["file"], media_type="video/mp4", filename=f"{task_id}.mp4")
