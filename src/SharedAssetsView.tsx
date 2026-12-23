import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import { Asset } from "./Preview";
import { groupSharedAssets } from "./sharedAssets";
import type { AssetEntry, Project, SharedAssetFile } from "./types";

const CATEGORIES = [
  "全部",
  "角色",
  "场景",
  "道具",
  "动作",
  "贴图",
  "音色",
  "其他",
] as const;

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function fileDialogFilters(kind: SharedAssetFile["kind"], ext: string) {
  if (kind === "model") {
    return [{ name: "3D 模型", extensions: ["blend", "glb", "gltf", "fbx", "obj"] }];
  }
  if (kind === "motion") {
    return [{ name: "动作文件", extensions: ["bvh", "blend"] }];
  }
  if (kind === "image") {
    return [{ name: "图片", extensions: ["png", "jpg", "jpeg", "webp"] }];
  }
  if (kind === "audio") {
    return [{ name: "音频", extensions: ["wav", "mp3", "m4a", "flac", "ogg"] }];
  }
  if (kind === "video") {
    return [{ name: "视频", extensions: ["mp4", "mov", "webm"] }];
  }
  return ext ? [{ name: ext.toUpperCase(), extensions: [ext] }] : undefined;
}

export default function SharedAssetsView({
  project,
  assets,
  refreshKey,
  onNotify,
}: {
  project: Project;
  assets: SharedAssetFile[];
  refreshKey: number;
  onNotify: (msg: string) => void;
}) {
  const [category, setCategory] = useState<string>("全部");
  const [entries, setEntries] = useState<AssetEntry[]>([]);
  const [localRevision, setLocalRevision] = useState(0);
  const [availability, setAvailability] = useState<Record<string, boolean>>({});
  const [copiedKey, setCopiedKey] = useState("");
  const [actionError, setActionError] = useState("");

  const effectiveRefreshKey = refreshKey + localRevision;

  useEffect(() => {
    let active = true;
    api
      .readAssetsCatalog(project.handle)
      .then((cat) => {
        if (active) setEntries(cat.assets);
      })
      .catch(() => {
        if (active) setEntries([]);
      });
    return () => {
      active = false;
    };
  }, [project.handle, effectiveRefreshKey]);

  const items = useMemo(
    () => groupSharedAssets(assets, entries),
    [assets, entries],
  );

  const visible = useMemo(
    () =>
      category === "全部"
        ? items
        : items.filter((item) => item.category === category),
    [items, category],
  );

  async function handleReplace(item: (typeof items)[number]) {
    setActionError("");
    try {
      const picked = await open({
        multiple: false,
        title: `选择要覆盖的文件：${item.file.name}`,
        filters: fileDialogFilters(item.file.kind, item.file.extension),
      });
      if (!picked || Array.isArray(picked)) return;
      await api.replaceSharedAsset(
        project.handle,
        picked,
        item.file.relativePath,
      );
      setAvailability((prev) => ({ ...prev, [item.key]: true }));
      setLocalRevision((v) => v + 1);
      onNotify(`已替换：${item.file.name}`);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  async function handleCopy(item: (typeof items)[number]) {
    setActionError("");
    try {
      await api.copySharedAsset(project.handle, item.file.relativePath);
      setCopiedKey(item.key);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === item.key ? "" : prev));
      }, 1500);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  async function handleReveal(item: (typeof items)[number]) {
    setActionError("");
    try {
      await api.revealSharedAsset(project.handle, item.file.relativePath);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  async function handleOpenInBlender(item: (typeof items)[number]) {
    setActionError("");
    try {
      await api.openInBlender(project.handle, "", item.file.relativePath);
      onNotify(`正在用 Blender 打开 ${item.file.name}`);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  function renderActions(item: (typeof items)[number]) {
    const exists = availability[item.key] !== false;
    const canBlender =
      item.file.kind === "model" || item.file.kind === "motion";
    return (
      <div className="shared-asset-actions">
        <button type="button" onClick={() => void handleReplace(item)}>
          {exists ? "替换" : "上传"}
        </button>
        <button
          type="button"
          disabled={!exists}
          onClick={() => void handleCopy(item)}
        >
          {copiedKey === item.key ? "已复制" : "复制"}
        </button>
        <button type="button" onClick={() => void handleReveal(item)}>
          打开
        </button>
        {canBlender && (
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleOpenInBlender(item)}
          >
            Blender
          </button>
        )}
      </div>
    );
  }

  return (
    <div className="studio-page">
      <header className="studio-page-header">
        <div>
          <h2>3D 公共资产库</h2>
          <p className="muted">
            管理跨集复用的角色/道具（.blend/.glb/.fbx）、场景母版（.blend）、动作/表情（.blend/.bvh）、贴图与角色音色。
          </p>
        </div>
        <button
          type="button"
          onClick={() =>
            void api.openDirectory(
              `${project.root.replace(/[\\/]+$/, "")}\\公共素材`,
            )
          }
        >
          打开文件夹
        </button>
      </header>

      <div className="mode-switch">
        {CATEGORIES.map((item) => (
          <button
            key={item}
            type="button"
            aria-pressed={category === item}
            onClick={() => setCategory(item)}
          >
            {item}
            {item === "全部"
              ? ` (${items.length})`
              : ` (${items.filter((a) => a.category === item).length})`}
          </button>
        ))}
      </div>

      {actionError && <p className="warning-text">{actionError}</p>}

      {!visible.length ? (
        <div className="empty-panel">
          <p className="muted">
            当前分类暂无资产文件。可直接将 .blend / .glb / .fbx / .bvh / .wav 放入对应子目录，并登记到 assets.json。
          </p>
        </div>
      ) : (
        <div className="shared-asset-grid">
          {visible.map((item) => {
            const title = item.entry?.name || item.file.name;
            const previewRef =
              item.thumbnail ||
              (item.file.kind === "image" ||
              item.file.kind === "audio" ||
              item.file.kind === "video"
                ? item.file.relativePath
                : "");

            return (
              <article
                key={item.key}
                className={`asset-card shared-asset-card${item.isCharacter ? " shared-character-card" : ""}`}
              >
                <div className="shared-character-head">
                  <div className="asset-name" title={title}>
                    {title}
                  </div>
                  {item.entry?.id && (
                    <small className="shared-character-id">
                      {item.entry.id}
                    </small>
                  )}
                </div>
                <div className="asset-path" title={item.file.relativePath}>
                  {item.file.relativePath} · {formatBytes(item.file.size)}
                </div>

                <div className="shared-character-media">
                  {previewRef ? (
                    <Asset
                      project={project}
                      document=""
                      reference={previewRef}
                      refreshKey={effectiveRefreshKey}
                      hero
                      compact
                      hideAvailableState
                      onAvailability={(exists) =>
                        setAvailability((prev) =>
                          prev[item.key] === exists
                            ? prev
                            : { ...prev, [item.key]: exists },
                        )
                      }
                    />
                  ) : (
                    <div className="media-placeholder">
                      <strong>.{item.file.extension.toUpperCase() || "FILE"}</strong>
                      <span className="muted">
                        {item.file.kind === "model"
                          ? "3D 资产（可点 Blender 打开）"
                          : item.file.kind === "motion"
                            ? "动作预设"
                            : item.category}
                      </span>
                    </div>
                  )}
                </div>

                {item.isCharacter && (
                  <div
                    className="shared-character-voice"
                    title={item.voiceRef || ui.episodeData.noVoice}
                  >
                    {item.voiceRef ? (
                      <>
                        <div className="shared-character-voice-label">
                          <span>音色</span>
                          <span className="shared-character-voice-name">
                            {item.voiceRef.replace(/.*[/\\]/, "")}
                          </span>
                        </div>
                        <Asset
                          project={project}
                          document=""
                          reference={item.voiceRef}
                          refreshKey={effectiveRefreshKey}
                          compact
                        />
                      </>
                    ) : (
                      <span className="muted">{ui.episodeData.noVoice}</span>
                    )}
                  </div>
                )}

                {renderActions(item)}
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
