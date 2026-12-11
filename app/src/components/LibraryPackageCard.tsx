import { useState, type ReactNode } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { tr } from "../i18n";
import { CommandButton } from "./CommandButton";
import { SettingCard, SettingNote } from "./SettingCard";

const filters = () => [{ name: tr("语料库包"), extensions: ["jpcorpus"] }];

interface Props {
  icon: ReactNode;
  importOnly?: boolean;
  onError: (message: string) => void;
}

export function LibraryPackageCard({ icon, importOnly, onError }: Props) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");

  const transfer = async (operation: "import" | "export") => {
    setBusy(true);
    setNote("");
    try {
      if (operation === "export") {
        const path = await save({ defaultPath: "JPOP Corpus.jpcorpus", filters: filters() });
        if (!path) return;
        const report = await api.exportLibraryPackage(path);
        const totalMissing = report.missingAudio + report.missingImages;
        setNote(totalMissing > 0
          ? tr("已导出 {files} 个文件，源库有 {missing} 个媒体路径找不到对应文件。", { files: report.files, missing: totalMissing })
          : tr("已导出 {files} 个文件。", { files: report.files }));
      } else {
        const path = await open({ multiple: false, filters: filters() });
        if (typeof path !== "string") return;
        setNote(tr("语料库已导入到 {path}，重启后打开。", { path: await api.importLibraryPackage(path) }));
      }
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <SettingCard
        icon={icon}
        title={tr("语料库包")}
        description={tr("用一个文件迁移语料、音频、歌词、封面和词典。")}
      >
        {!importOnly && <CommandButton icon="export" disabled={busy} label={tr("导出完整语料库…")} onClick={() => void transfer("export")} />}
        <CommandButton icon="import" disabled={busy} label={tr("导入语料库包…")} onClick={() => void transfer("import")} />
      </SettingCard>
      {busy && <SettingNote>{tr("正在处理语料库包…")}</SettingNote>}
      {note && <SettingNote>{note}</SettingNote>}
    </>
  );
}
