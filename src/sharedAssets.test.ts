import { describe, expect, it } from "vitest";
import { groupSharedAssets } from "./sharedAssets";
import type { AssetEntry, SharedAssetFile } from "./types";

function file(
  relativePath: string,
  category: string,
  kind: SharedAssetFile["kind"],
  extension = "",
): SharedAssetFile {
  const name = relativePath.replace(/.*[/\\]/, "");
  return {
    name,
    category,
    relativePath,
    kind,
    extension: extension || name.split(".").pop() || "",
    size: 1024,
    modifiedAt: "2026-12-23T09:00:00+08:00",
  };
}

describe("groupSharedAssets", () => {
  it("merges 3-view image, 3D model, thumbnail, and voice into one character card", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.png", "角色", "image", "png"),
      file("公共素材/角色/秦墨.blend", "角色", "model", "blend"),
      file("公共素材/角色/秦墨.thumb.png", "角色", "image", "png"),
      file("公共素材/音色/秦墨_参考.wav", "音色", "audio", "wav"),
      file("公共素材/场景/王宫大殿.blend", "场景", "model", "blend"),
      file("公共素材/动作/点头.bvh", "动作", "motion", "bvh"),
    ];
    const entries: AssetEntry[] = [
      {
        id: "CHAR_QINMO",
        type: "character",
        name: "秦墨",
        file: "公共素材/角色/秦墨.blend",
        turnaround: "公共素材/角色/秦墨.png",
        thumbnail: "公共素材/角色/秦墨.thumb.png",
        voice: { refPath: "公共素材/音色/秦墨_参考.wav" },
      },
    ];
    const items = groupSharedAssets(files, entries);
    expect(items).toHaveLength(3);
    expect(items[0]).toMatchObject({
      key: "CHAR_QINMO",
      isCharacter: true,
      hasDualTabs: true,
      turnaroundRef: "公共素材/角色/秦墨.png",
      modelRef: "公共素材/角色/秦墨.blend",
      thumbnail: "公共素材/角色/秦墨.thumb.png",
      voiceRef: "公共素材/音色/秦墨_参考.wav",
    });
    expect(items[1]).toMatchObject({
      hasDualTabs: false,
      modelRef: "公共素材/场景/王宫大殿.blend",
    });
    expect(items[1].primaryFile.relativePath).toBe("公共素材/场景/王宫大殿.blend");
    expect(items[2].hasDualTabs).toBe(false);
    expect(items[2].primaryFile.relativePath).toBe("公共素材/动作/点头.bvh");
  });

  it("enables dual tabs for props while keeping scenes reference-only and hiding standalone voices", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/场景/王宫大殿.png", "场景", "image", "png"),
      file("公共素材/道具/玉佩.png", "道具", "image", "png"),
      file("公共素材/音色/旁白.mp3", "音色", "audio", "mp3"),
    ];
    const items = groupSharedAssets(files, []);
    expect(items).toHaveLength(2);
    expect(items.find((i) => i.category === "场景")?.hasDualTabs).toBe(false);
    expect(items.find((i) => i.category === "道具")?.hasDualTabs).toBe(true);
  });

  it("groups _正面 / _侧面 / _背面 cropped single views into the parent character card", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/角色/林汐.jpg", "角色", "image", "jpg"),
      file("公共素材/角色/林汐_正面.jpg", "角色", "image", "jpg"),
      file("公共素材/角色/林汐_侧面.jpg", "角色", "image", "jpg"),
      file("公共素材/角色/林汐_背面.jpg", "角色", "image", "jpg"),
    ];
    const items = groupSharedAssets(files, []);
    expect(items).toHaveLength(1);
    expect(items[0].turnaroundRef).toBe("公共素材/角色/林汐.jpg");
    expect(items[0].singleViews?.front?.relativePath).toBe("公共素材/角色/林汐_正面.jpg");
    expect(items[0].singleViews?.side?.relativePath).toBe("公共素材/角色/林汐_侧面.jpg");
    expect(items[0].singleViews?.back?.relativePath).toBe("公共素材/角色/林汐_背面.jpg");
  });

  it("auto-pairs unindexed turnaround image, glb model, thumbnail, and voice by stem", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/音色/阿圆.mp3", "音色", "audio", "mp3"),
      file("公共素材/角色/阿圆.jpg", "角色", "image", "jpg"),
      file("公共素材/角色/阿圆.glb", "角色", "model", "glb"),
      file("公共素材/角色/阿圆.thumb.png", "角色", "image", "png"),
    ];
    const items = groupSharedAssets(files, []);
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({
      title: "阿圆",
      isCharacter: true,
      hasDualTabs: true,
      turnaroundRef: "公共素材/角色/阿圆.jpg",
      modelRef: "公共素材/角色/阿圆.glb",
      thumbnail: "公共素材/角色/阿圆.thumb.png",
      voiceRef: "公共素材/音色/阿圆.mp3",
    });
  });

  it("keeps turnaround-only character card with dual tabs ready for uploading a 3D model", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/角色/林汐.jpg", "角色", "image", "jpg"),
      file("公共素材/音色/林汐.mp3", "音色", "audio", "mp3"),
    ];
    const items = groupSharedAssets(files, []);
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({
      title: "林汐",
      isCharacter: true,
      hasDualTabs: true,
      turnaroundRef: "公共素材/角色/林汐.jpg",
      modelRef: undefined,
      voiceRef: "公共素材/音色/林汐.mp3",
    });
  });
});
