import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import { Asset } from "./Preview";
import { groupSharedAssets, type SharedAssetCardItem } from "./sharedAssets";
import type { AssetEntry, AssetType, Project, SharedAssetFile } from "./types";

const BASE_CATEGORIES = ["角色", "场景", "道具", "动作", "贴图"] as const;

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function categoryToAssetType(category: string): AssetType {
  if (category === "角色") return "character";
  if (category === "场景") return "scene";
  if (category === "道具") return "prop";
  if (category === "动作") return "motion";
  if (category === "贴图") return "texture";
  return "voice";
}

function extOf(path: string): string {
  const m = path.match(/\.([a-zA-Z0-9]+)$/);
  return (m?.[1] || "").toLowerCase();
}

function fileDialogFilters(slot: "turnaround" | "model" | "other", kind?: SharedAssetFile["kind"], ext?: string) {
  if (slot === "turnaround") {
    return [{ name: "三视图 / 概念图", extensions: ["png", "jpg", "jpeg", "webp"] }];
  }
  if (slot === "model") {
    return [{ name: "3D 模型", extensions: ["glb", "blend", "gltf", "fbx", "obj"] }];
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
  const [category, setCategory] = useState<string>("角色");
  const [entries, setEntries] = useState<AssetEntry[]>([]);
  const [localRevision, setLocalRevision] = useState(0);
  const [cardTabs, setCardTabs] = useState<Record<string, "turnaround" | "views" | "model">>({});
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
    () => groupSharedAssets(assets, entries).filter((item) => item.category !== "音色"),
    [assets, entries],
  );

  const categories = useMemo(() => {
    const hasOther = items.some((a) => !BASE_CATEGORIES.includes(a.category as (typeof BASE_CATEGORIES)[number]));
    return hasOther ? [...BASE_CATEGORIES, "其他"] : [...BASE_CATEGORIES];
  }, [items]);

  const visible = useMemo(
    () =>
      category === "其他"
        ? items.filter(
            (item) => !BASE_CATEGORIES.includes(item.category as (typeof BASE_CATEGORIES)[number]),
          )
        : items.filter((item) => item.category === category),
    [items, category],
  );

  function activeTabFor(item: SharedAssetCardItem): "turnaround" | "views" | "model" {
    const saved = cardTabs[item.key];
    if (saved) return saved;
    // Default to 3视图 when present (or character without model yet), otherwise 3D模型.
    if (item.turnaroundFile || item.turnaroundRef || (item.isCharacter && !item.modelFile)) {
      return "turnaround";
    }
    return "model";
  }

  async function upsertSlotInCatalog(
    item: SharedAssetCardItem,
    slot: "turnaround" | "model",
    relPath: string,
  ) {
    const baseEntry: AssetEntry = item.entry
      ? { ...item.entry }
      : {
          id: item.title,
          type: categoryToAssetType(item.category),
          name: item.title,
          file: item.modelRef ?? "",
          turnaround: item.turnaroundRef ?? null,
          thumbnail: item.thumbnail ?? null,
          voice: item.voiceRef ? { refPath: item.voiceRef } : null,
        };
    if (slot === "turnaround") {
      baseEntry.turnaround = relPath;
    } else {
      baseEntry.file = relPath;
      baseEntry.format = extOf(relPath);
    }
    await api.upsertAsset(project.handle, baseEntry);
  }

  async function handleReplaceSlot(
    item: SharedAssetCardItem,
    slot: "turnaround" | "model" | "other",
  ) {
    setActionError("");
    const existingRel =
      slot === "turnaround"
        ? item.turnaroundRef
        : slot === "model"
          ? item.modelRef
          : item.primaryFile.relativePath;
    const label = slot === "turnaround" ? "三视图" : slot === "model" ? "3D 模型" : item.primaryFile.name;
    try {
      const picked = await open({
        multiple: false,
        title: existingRel
          ? `替换${label}：${item.title}`
          : `上传${label}：${item.title}`,
        filters: fileDialogFilters(slot, item.primaryFile.kind, item.primaryFile.extension),
      });
      if (!picked || Array.isArray(picked)) return;
      const pickedExt = extOf(picked) || (slot === "turnaround" ? "png" : "glb");
      const targetRel =
        existingRel ||
        (slot === "turnaround"
          ? `公共素材/${item.category}/${item.stem}.${pickedExt}`
          : `公共素材/${item.category}/${item.stem}.${pickedExt}`);
      await api.replaceSharedAsset(project.handle, picked, targetRel);
      if (slot === "turnaround" || slot === "model") {
        // Persist binding in assets.json whenever uploading a new slot or updating an existing entry.
        if (!existingRel || item.entry) {
          await upsertSlotInCatalog(item, slot, targetRel).catch(() => {});
        }
      }
      setAvailability((prev) => ({ ...prev, [targetRel]: true }));
      setLocalRevision((v) => v + 1);
      onNotify(`${existingRel ? "已替换" : "已上传"} ${item.title} · ${label}`);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  async function handleCopy(relPath: string, key: string) {
    setActionError("");
    try {
      await api.copySharedAsset(project.handle, relPath);
      setCopiedKey(key);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? "" : prev));
      }, 1500);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  async function handleReveal(relPath: string) {
    setActionError("");
    try {
      await api.revealSharedAsset(project.handle, relPath);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  async function handleOpenInBlender(relPath: string, label: string) {
    setActionError("");
    try {
      await api.openInBlender(project.handle, "", relPath);
      onNotify(`正在用 Blender 打开 ${label}`);
    } catch (e) {
      setActionError(errorMessage(e));
    }
  }

  function renderDualTabActions(item: SharedAssetCardItem, tab: "turnaround" | "views" | "model") {
    if (tab === "views") {
      const sv = item.singleViews;
      const firstRel =
        sv?.front?.relativePath || sv?.side?.relativePath || sv?.back?.relativePath || item.turnaroundRef;
      return (
        <div className="shared-asset-actions">
          <button
            type="button"
            disabled={!sv?.front}
            onClick={() =>
              sv?.front && void handleCopy(sv.front.relativePath, `${item.key}:front`)
            }
          >
            {copiedKey === `${item.key}:front` ? "已复制" : "正面"}
          </button>
          <button
            type="button"
            disabled={!sv?.side}
            onClick={() =>
              sv?.side && void handleCopy(sv.side.relativePath, `${item.key}:side`)
            }
          >
            {copiedKey === `${item.key}:side` ? "已复制" : "侧面"}
          </button>
          <button
            type="button"
            disabled={!sv?.back}
            onClick={() =>
              sv?.back && void handleCopy(sv.back.relativePath, `${item.key}:back`)
            }
          >
            {copiedKey === `${item.key}:back` ? "已复制" : "背面"}
          </button>
          <button
            type="button"
            disabled={!firstRel}
            onClick={() => firstRel && void handleReveal(firstRel)}
          >
            打开
          </button>
        </div>
      );
    }
    const relPath = tab === "turnaround" ? item.turnaroundRef : item.modelRef;
    const exists = Boolean(relPath) && availability[relPath!] !== false;
    const copyKey = `${item.key}:${tab}`;
    return (
      <div className="shared-asset-actions">
        <button type="button" onClick={() => void handleReplaceSlot(item, tab)}>
          {exists ? "替换" : "上传"}
        </button>
        <button
          type="button"
          disabled={!exists}
          onClick={() => relPath && void handleCopy(relPath, copyKey)}
        >
          {copiedKey === copyKey ? "已复制" : "复制"}
        </button>
        <button
          type="button"
          disabled={!relPath}
          onClick={() => relPath && void handleReveal(relPath)}
        >
          打开
        </button>
        {tab === "model" && (
          <button
            type="button"
            className="primary-button"
            disabled={!exists}
            onClick={() => relPath && void handleOpenInBlender(relPath, item.title)}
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
          <h2>公共资产库</h2>
          <p className="muted">
            角色与关键道具支持「3视图 / 参考图 + 3D模型」双选项卡；场景仅作为视觉参考图，供 Codex / 反重力 编写 Three.js 舞台脚本使用。
          </p>
        </div>
        <button
          type="button"
          onClick={() =>
            void api.openDirectory(`${project.root.replace(/[\\/]+$/, "")}\\公共素材`)
          }
        >
          打开文件夹
        </button>
      </header>

      <div className="mode-switch">
        {categories.map((item) => {
          const count =
            item === "其他"
              ? items.filter(
                  (a) => !BASE_CATEGORIES.includes(a.category as (typeof BASE_CATEGORIES)[number]),
                ).length
              : items.filter((a) => a.category === item).length;
          return (
            <button
              key={item}
              type="button"
              aria-pressed={category === item}
              onClick={() => setCategory(item)}
            >
              {item} ({count})
            </button>
          );
        })}
      </div>

      {actionError && <p className="warning-text">{actionError}</p>}

      {!visible.length ? (
        <div className="empty-panel">
          <p className="muted">
            当前分类暂无资产文件。可直接将三视图图片或 .blend / .glb / .fbx / .bvh / .wav 放入对应子目录。
          </p>
        </div>
      ) : (
        <div className="shared-asset-grid">
          {visible.map((item) => {
            if (item.hasDualTabs) {
              const tab = activeTabFor(item);
              const activeRel = tab === "turnaround" ? item.turnaroundRef : item.modelRef;
              const activeFile = tab === "turnaround" ? item.turnaroundFile : item.modelFile;
              const modelPreviewRef = item.thumbnail;
              const extLabel =
                activeFile?.extension?.toUpperCase() ||
                (activeRel ? extOf(activeRel).toUpperCase() : "");

              return (
                <article
                  key={item.key}
                  className={`asset-card shared-asset-card${item.isCharacter ? " shared-character-card" : ""}`}
                >
                  <div className="shared-character-head">
                    <div className="asset-name" title={item.title}>
                      {item.title}
                    </div>
                    {item.entry?.id && (
                      <small className="shared-character-id">{item.entry.id}</small>
                    )}
                  </div>

                  <div className="mode-switch shot-mode-switch shared-card-tabs">
                    <button
                      type="button"
                      aria-pressed={tab === "turnaround"}
                      onClick={() =>
                        setCardTabs((prev) => ({ ...prev, [item.key]: "turnaround" }))
                      }
                    >
                      {item.isCharacter ? "3视图" : "参考图"}
                    </button>
                    {(item.isCharacter || Boolean(item.singleViews)) && (
                      <button
                        type="button"
                        aria-pressed={tab === "views"}
                        onClick={() =>
                          setCardTabs((prev) => ({ ...prev, [item.key]: "views" }))
                        }
                      >
                        单图
                      </button>
                    )}
                    <button
                      type="button"
                      aria-pressed={tab === "model"}
                      onClick={() =>
                        setCardTabs((prev) => ({ ...prev, [item.key]: "model" }))
                      }
                    >
                      3D模型
                    </button>
                  </div>

                  <div className="asset-path" title={activeRel || ""}>
                    {tab === "views"
                      ? item.singleViews
                        ? `${item.stem}_正面 / 侧面 / 背面（点击按钮直接复制）`
                        : "尚未裁切单图（_正面 / _侧面 / _背面）"
                      : activeRel
                        ? `${activeRel}${activeFile ? ` · ${formatBytes(activeFile.size)}` : ""}`
                        : tab === "turnaround"
                          ? item.isCharacter
                            ? "尚未上传 3视图"
                            : "尚未上传参考图"
                          : "尚未上传 3D 模型"}
                  </div>

                  <div className="shared-character-media shared-media-frame">
                    {tab === "turnaround" ? (
                      item.turnaroundRef ? (
                        <Asset
                          project={project}
                          document=""
                          reference={item.turnaroundRef}
                          refreshKey={effectiveRefreshKey}
                          hero
                          compact
                          hideAvailableState
                          onAvailability={(exists) =>
                            setAvailability((prev) =>
                              prev[item.turnaroundRef!] === exists
                                ? prev
                                : { ...prev, [item.turnaroundRef!]: exists },
                            )
                          }
                        />
                      ) : (
                        <div className="media-placeholder">
                          <strong>
                            {item.isCharacter ? "暂无 3视图" : "暂无参考图"}
                          </strong>
                          <span className="muted">点击下方「上传」添加</span>
                        </div>
                      )
                    ) : tab === "views" ? (
                      item.singleViews ? (
                        <div className="shared-single-views-grid">
                          {(
                            [
                              ["front", "正面", item.singleViews.front],
                              ["side", "侧面", item.singleViews.side],
                              ["back", "背面", item.singleViews.back],
                            ] as const
                          ).map(([role, label, file]) => (
                            <button
                              key={role}
                              type="button"
                              className="shared-single-view-cell"
                              disabled={!file}
                              title={file ? `点击复制 ${file.name}` : `缺少${label}单图`}
                              onClick={() =>
                                file && void handleCopy(file.relativePath, `${item.key}:${role}`)
                              }
                            >
                              {file ? (
                                <Asset
                                  project={project}
                                  document=""
                                  reference={file.relativePath}
                                  refreshKey={effectiveRefreshKey}
                                  hero
                                  compact
                                  hideAvailableState
                                />
                              ) : (
                                <span className="muted">—</span>
                              )}
                              <span className="shared-single-view-tag">
                                {copiedKey === `${item.key}:${role}` ? "已复制" : label}
                              </span>
                            </button>
                          ))}
                        </div>
                      ) : (
                        <div className="media-placeholder">
                          <strong>暂无裁切单图</strong>
                          <span className="muted">
                            放入 {item.stem}_正面 / _侧面 / _背面 即可自动归组
                          </span>
                        </div>
                      )
                    ) : modelPreviewRef ? (
                      <Asset
                        project={project}
                        document=""
                        reference={modelPreviewRef}
                        refreshKey={effectiveRefreshKey}
                        hero
                        compact
                        hideAvailableState
                      />
                    ) : item.modelRef ? (
                      <div className="media-placeholder">
                        <strong>.{extLabel || "3D"}</strong>
                        <span className="muted">已就绪，可点 Blender 打开</span>
                      </div>
                    ) : (
                      <div className="media-placeholder">
                        <strong>尚未上传 3D 模型</strong>
                        <span className="muted">点击下方上传 .glb / .blend</span>
                      </div>
                    )}
                  </div>

                  {item.isCharacter && tab === "turnaround" && (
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

                  {renderDualTabActions(item, tab)}
                </article>
              );
            }

            // Standalone single-slot asset (motion, texture, standalone voice, ungrouped scene/prop)
            const f = item.primaryFile;
            const previewRef =
              item.thumbnail ||
              (f.kind === "image" || f.kind === "audio" || f.kind === "video"
                ? f.relativePath
                : "");
            const exists = availability[f.relativePath] !== false;
            const canBlender = f.kind === "model" || f.kind === "motion";

            return (
              <article key={item.key} className="asset-card shared-asset-card">
                <div className="shared-character-head">
                  <div className="asset-name" title={item.title}>
                    {item.title}
                  </div>
                  {item.entry?.id && (
                    <small className="shared-character-id">{item.entry.id}</small>
                  )}
                </div>
                <div className="asset-path" title={f.relativePath}>
                  {f.relativePath} · {formatBytes(f.size)}
                </div>

                <div
                  className={
                    f.kind === "audio"
                      ? "shared-character-media"
                      : "shared-character-media shared-media-frame"
                  }
                >
                  {previewRef ? (
                    <Asset
                      project={project}
                      document=""
                      reference={previewRef}
                      refreshKey={effectiveRefreshKey}
                      hero
                      compact
                      hideAvailableState
                      onAvailability={(ok) =>
                        setAvailability((prev) =>
                          prev[f.relativePath] === ok
                            ? prev
                            : { ...prev, [f.relativePath]: ok },
                        )
                      }
                    />
                  ) : (
                    <div className="media-placeholder">
                      <strong>.{f.extension.toUpperCase() || "FILE"}</strong>
                      <span className="muted">
                        {f.kind === "model"
                          ? "3D 资产（可点 Blender 打开）"
                          : f.kind === "motion"
                            ? "动作预设"
                            : item.category}
                      </span>
                    </div>
                  )}
                </div>

                <div className="shared-asset-actions">
                  <button type="button" onClick={() => void handleReplaceSlot(item, "other")}>
                    {exists ? "替换" : "上传"}
                  </button>
                  <button
                    type="button"
                    disabled={!exists}
                    onClick={() => void handleCopy(f.relativePath, item.key)}
                  >
                    {copiedKey === item.key ? "已复制" : "复制"}
                  </button>
                  <button type="button" onClick={() => void handleReveal(f.relativePath)}>
                    打开
                  </button>
                  {canBlender && (
                    <button
                      type="button"
                      className="primary-button"
                      onClick={() => void handleOpenInBlender(f.relativePath, item.title)}
                    >
                      Blender
                    </button>
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
