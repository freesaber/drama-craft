import { useMemo, useState } from "react";
import { api } from "./api";
import { Asset } from "./Preview";
import type { Project, SharedAssetFile } from "./types";

const CATEGORIES = ["全部", "角色", "场景", "机位图", "道具", "其他"] as const;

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

  const visible = useMemo(
    () =>
      category === "全部"
        ? assets
        : assets.filter((item) => item.category === category),
    [assets, category],
  );

  return (
    <div className="studio-page">
      <header className="studio-page-header">
        <div>
          <h2>公共素材库</h2>
          <p className="muted">
            跨集复用的角色设定、场景主图、机位图与道具。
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
              ? ` (${assets.length})`
              : ` (${assets.filter((a) => a.category === item).length})`}
          </button>
        ))}
      </div>

      {!visible.length ? (
        <div className="empty-panel">
          <p className="muted">当前分类暂无素材文件。</p>
        </div>
      ) : (
        <div className="shared-asset-grid">
          {visible.map((item) =>
            item.kind === "image" || item.kind === "audio" || item.kind === "video" ? (
              <Asset
                key={item.relativePath}
                project={project}
                document=""
                reference={item.relativePath}
                refreshKey={refreshKey}
                hero
              />
            ) : (
              <article key={item.relativePath} className="asset-card">
                <div className="asset-name">{item.name}</div>
                <div className="asset-path">{item.relativePath}</div>
                <span className="asset-state">{item.category}</span>
              </article>
            ),
          )}
        </div>
      )}
    </div>
  );
}
