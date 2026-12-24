import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import { Asset } from "./Preview";
import {
  groupSharedAssets,
  parseCharacterAssetBindings,
  type CharacterAssetBinding,
} from "./sharedAssets";
import type { Project, SharedAssetFile } from "./types";

const BASE_CATEGORIES = [
  "全部",
  "角色",
  "场景",
  "机位图",
  "道具",
  "其他",
] as const;

export default function SharedAssetsView({
  project,
  assets,
  refreshKey,
}: {
  project: Project;
  assets: SharedAssetFile[];
  refreshKey: number;
}) {
  const [category, setCategory] = useState<string>("全部");
  const [bindings, setBindings] = useState<CharacterAssetBinding[]>([]);
  const [localRevision, setLocalRevision] = useState(0);
  const [availability, setAvailability] = useState<Record<string, boolean>>({});
  const [copiedKey, setCopiedKey] = useState("");
  const [actionError, setActionError] = useState("");

  const effectiveRefreshKey = refreshKey + localRevision;

  useEffect(() => {
    let active = true;
    api
      .read(project.handle, "assets.json")
      .then((snap) => {
        if (active) setBindings(parseCharacterAssetBindings(snap.text));
      })
      .catch(() => {
        if (active) setBindings([]);
      });
    return () => {
      active = false;
    };
  }, [project.handle, effectiveRefreshKey]);

  const items = useMemo(
    () => groupSharedAssets(assets, bindings),
    [assets, bindings],
  );

  const hasStandaloneVoices = useMemo(
    () => items.some((item) => item.category === "音色"),
    [items],
  );

  const categories = useMemo(
    () =>
      hasStandaloneVoices
        ? [...BASE_CATEGORIES.slice(0, -1), "音色", "其他"]
        : [...BASE_CATEGORIES],
    [hasStandaloneVoices],
  );

  useEffect(() => {
    if (category === "音色" && !hasStandaloneVoices) {
      setCategory("全部");
    }
  }, [category, hasStandaloneVoices]);

  const visible = useMemo(
    () =>
      category === "全部"
        ? items
        : items.filter((item) => item.category === category),
    [items, category],
  );

  async function handleReplace(item: (typeof items)[number]) {
    setActionError("");
    const filters =
      item.file.kind === "image"
        ? [{ name: "图片", extensions: ["png", "jpg", "jpeg", "webp"] }]
        : item.file.kind === "audio"
          ? [{ name: "音频", extensions: ["mp3", "wav", "m4a", "flac"] }]
          : item.file.kind === "video"
            ? [{ name: "视频", extensions: ["mp4", "mov", "webm"] }]
            : undefined;
    try {
      const picked = await open({
        multiple: false,
        title: `选择要覆盖的文件：${item.file.name}`,
        filters,
      });
      if (!picked || Array.isArray(picked)) return;
      await api.replaceSharedAsset(
        project.handle,
        picked,
        item.file.relativePath,
      );
      setAvailability((prev) => ({ ...prev, [item.key]: true }));
      setLocalRevision((v) => v + 1);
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

  function renderActions(item: (typeof items)[number]) {
    const exists = availability[item.key] !== false;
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
      </div>
    );
  }

  return (
    <div className="studio-page">
      <header className="studio-page-header">
        <div>
          <h2>公共素材库</h2>
          <p className="muted">
            跨集复用的角色设定与音色、场景主图、机位图与道具。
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
        {categories.map((item) => (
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
          <p className="muted">当前分类暂无素材文件。</p>
        </div>
      ) : (
        <div className="shared-asset-grid">
          {visible.map((item) => {
            if (item.isCharacter && item.file.kind === "image") {
              const title = item.characterName || item.file.name;
              return (
                <article
                  key={item.key}
                  className="asset-card shared-asset-card shared-character-card"
                >
                  <div className="shared-character-head">
                    <div className="asset-name" title={title}>
                      {title}
                    </div>
                    {item.characterId && (
                      <small className="shared-character-id">
                        {item.characterId}
                      </small>
                    )}
                  </div>
                  <div className="asset-path" title={item.file.relativePath}>
                    {item.file.relativePath}
                  </div>
                  <div className="shared-character-media">
                    <Asset
                      project={project}
                      document=""
                      reference={item.file.relativePath}
                      refreshKey={effectiveRefreshKey}
                      zoomable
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
                  </div>
                  <div
                    className="shared-character-voice"
                    title={item.voice || ui.episodeData.noVoice}
                  >
                    {item.voice ? (
                      <>
                        <div className="shared-character-voice-label">
                          <span>音色</span>
                          <span className="shared-character-voice-name">
                            {item.voice.replace(/.*[/\\]/, "")}
                          </span>
                        </div>
                        <Asset
                          project={project}
                          document=""
                          reference={item.voice}
                          refreshKey={effectiveRefreshKey}
                          compact
                        />
                      </>
                    ) : (
                      <span className="muted">{ui.episodeData.noVoice}</span>
                    )}
                  </div>
                  {renderActions(item)}
                </article>
              );
            }
            const isMedia =
              item.file.kind === "image" ||
              item.file.kind === "audio" ||
              item.file.kind === "video";
            return (
              <article
                key={item.key}
                className="asset-card shared-asset-card"
              >
                <div className="asset-name" title={item.file.name}>
                  {item.file.name}
                </div>
                <div className="asset-path" title={item.file.relativePath}>
                  {item.file.relativePath}
                </div>
                {isMedia ? (
                  <div className="shared-character-media">
                    <Asset
                      project={project}
                      document=""
                      reference={item.file.relativePath}
                      refreshKey={effectiveRefreshKey}
                      zoomable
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
                  </div>
                ) : (
                  <span className="asset-state">{item.category}</span>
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
