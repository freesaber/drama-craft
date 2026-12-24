import type { GenerationRecord } from "./types";

export interface ResolutionDisplay {
  isManual: boolean;
  badge: string;
  detail: string;
}

export function isManualUploadRecord(
  record: Pick<
    GenerationRecord,
    "taskId" | "localFile" | "platform" | "model" | "provider" | "tier" | "resolution"
  >,
): boolean {
  const local = record.localFile ?? "";
  const taskId = record.taskId ?? "";
  if (/_upload_/i.test(local) || /^upload[_-]/i.test(taskId)) {
    return true;
  }
  if (record.resolution.trim() === "手动") {
    return true;
  }
  const hasProvider = Boolean(
    record.platform || record.model || record.provider?.profileId,
  );
  const tier = (record.tier ?? "manual").toLowerCase();
  return !hasProvider && tier === "manual";
}

export function formatResolutionDisplay(
  record: Pick<
    GenerationRecord,
    "taskId" | "localFile" | "platform" | "model" | "provider" | "tier" | "resolution"
  >,
): ResolutionDisplay {
  if (isManualUploadRecord(record)) {
    return {
      isManual: true,
      badge: "手动",
      detail: "",
    };
  }
  const trimmed = record.resolution.trim();
  if (!trimmed) {
    return {
      isManual: false,
      badge: "—",
      detail: "",
    };
  }
  const match = trimmed.match(/(\d{3,4})\s*[pP]/);
  if (match) {
    const badge = `${match[1]}P`;
    const detail = trimmed.toUpperCase() === badge ? "" : trimmed;
    return {
      isManual: false,
      badge,
      detail,
    };
  }
  return {
    isManual: false,
    badge: trimmed,
    detail: "",
  };
}
