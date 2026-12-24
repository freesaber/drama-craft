import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import { withMediaRevision } from "./mediaUrl";
import type { Media, Project } from "./types";

export function Asset({
  project,
  document,
  reference,
  refreshKey,
  hero = false,
  compact = false,
  zoomable = false,
  hideAvailableState = false,
  onAvailability,
}: {
  project: Project;
  document: string;
  reference: string;
  refreshKey: number;
  hero?: boolean;
  compact?: boolean;
  zoomable?: boolean;
  hideAvailableState?: boolean;
  onAvailability?: (exists: boolean) => void;
}) {
  const [media, setMedia] = useState<Media | null>(null);
  const [error, setError] = useState("");
  const [failed, setFailed] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const availabilityCallback = useRef(onAvailability);
  availabilityCallback.current = onAvailability;
  useEffect(() => {
    let active = true;
    setMedia(null);
    setError("");
    setFailed(false);
    setExpanded(false);
    api
      .media(project.handle, document, reference)
      .then((value) => {
        if (active) {
          setMedia(value);
          availabilityCallback.current?.(value.exists);
        }
      })
      .catch((e) => {
        if (active) {
          setError(errorMessage(e));
          availabilityCallback.current?.(false);
        }
      });
    return () => {
      active = false;
    };
  }, [project.handle, document, reference, refreshKey]);
  const src = media?.path
    ? withMediaRevision(
        convertFileSrc(media.path),
        `${refreshKey}:${media.revision ?? ""}`,
      )
    : "";
  return (
    <article className={`asset-card${compact ? " compact" : ""}`}>
      {!compact && (
        <>
          <div className="asset-name" title={reference}>
            {reference.replace(/.*[/\\]/, "")}
          </div>
          <div className="asset-path" title={reference}>
            {reference}
          </div>
        </>
      )}
      {error && <p className="warning-text">{error}</p>}
      {expanded && src && createPortal(
        <dialog
          className="shot-image-dialog"
          aria-label="图片预览"
          ref={(dialog) => {
            if (dialog && !dialog.open) dialog.showModal();
          }}
          onClose={() => setExpanded(false)}
          onClick={(event) => {
            if (event.target === event.currentTarget) event.currentTarget.close();
          }}
        >
          <header>
            <strong>{reference.replace(/.*[/\\]/, "")}</strong>
            <button type="button" onClick={(event) => event.currentTarget.closest("dialog")?.close()}>
              关闭
            </button>
          </header>
          <img src={src} alt={reference} />
        </dialog>,
        window.document.body,
      )}
      {media && (
        <>
          {!compact && (!hideAvailableState || !media.exists) && (
            <span className={`asset-state ${media.exists ? "" : "missing"}`}>
              {media.exists ? ui.available : ui.missing}
            </span>
          )}
          {hero && !media.exists && (
            <div className="media-placeholder">
              <span>▧</span>
              {ui.missing}
            </div>
          )}
          {src &&
            !failed &&
            (media.kind === "image" ? (
              <img
                key={src}
                src={src}
                alt={reference}
                {...(zoomable && {
                  role: "button",
                  tabIndex: 0,
                  title: "点击放大查看",
                  "aria-haspopup": "dialog" as const,
                  onClick: () => setExpanded(true),
                  onKeyDown: (event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      setExpanded(true);
                    }
                  },
                })}
                onError={() => {
                  setFailed(true);
                  availabilityCallback.current?.(false);
                }}
              />
            ) : media.kind === "audio" ? (
              <audio
                src={src}
                controls
                preload="none"
                onError={() => setFailed(true)}
              />
            ) : (
              <video
                src={src}
                controls
                preload="none"
                onError={() => setFailed(true)}
              />
            ))}
          {failed && <p className="warning-text">{ui.decodeError}</p>}
        </>
      )}
    </article>
  );
}
export default function Preview({ text }: { text: string }) {
  return (
    <div className="markdown-body">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        skipHtml
        components={{
          // Links and images are inert here. Only the local asset panel requests media.
          a: ({ children }) => (
            <span className="document-link">{children}</span>
          ),
          img: ({ alt }) => (
            <span className="image-placeholder">▧ {alt || ui.assets}</span>
          ),
        }}
      >
        {text}
      </ReactMarkdown>
    </div>
  );
}
