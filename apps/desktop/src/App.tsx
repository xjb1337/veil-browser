import { useCallback, useEffect, useRef, useState } from "react";
import { KernelView } from "./components/KernelView";
import { ProfileModal } from "./components/ProfileModal";
import { ProfileTable } from "./components/ProfileTable";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { TemplateModal } from "./components/TemplateModal";
import { TemplateView } from "./components/TemplateView";
import { ToastContainer, type ToastItem } from "./components/Toast";
import { api } from "./lib/api";
import type {
  AddKernelRequest,
  ApiInfo,
  CreateProfileRequest,
  CreateTemplateRequest,
  KernelEntry,
  ProfileTemplate,
  ProfileWithStatus,
  UpdateProfileRequest,
  UpdateTemplateRequest,
} from "./types";

export function App() {
  const [tab, setTab] = useState<NavTab>("profiles");
  const [profiles, setProfiles] = useState<ProfileWithStatus[]>([]);
  const [templates, setTemplates] = useState<ProfileTemplate[]>([]);
  const [kernels, setKernels] = useState<KernelEntry[]>([]);
  const [apiInfo, setApiInfo] = useState<ApiInfo | null>(null);
  const [busyIds, setBusyIds] = useState<Record<string, boolean>>({});
  const [busyTemplateId, setBusyTemplateId] = useState<string | null>(null);

  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<ProfileWithStatus | null>(null);
  const [initialTemplate, setInitialTemplate] = useState<ProfileTemplate | null>(null);

  const [tplModalOpen, setTplModalOpen] = useState(false);
  const [editingTpl, setEditingTpl] = useState<ProfileTemplate | null>(null);
  const [prefillTpl, setPrefillTpl] = useState<CreateTemplateRequest | null>(null);

  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastSeq = useRef(1);

  const pushToast = useCallback(
    (kind: ToastItem["kind"], message: string) => {
      const id = toastSeq.current++;
      setToasts((prev) => [...prev.slice(-3), { id, kind, message }]);
      setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, 2800);
    },
    []
  );

  const refreshAll = useCallback(async () => {
    try {
      const [pList, tList, kList, info] = await Promise.all([
        api.listProfiles(),
        api.listTemplates(),
        api.listKernels(),
        api.getApiInfo(),
      ]);
      setProfiles(pList);
      setTemplates(tList);
      setKernels(kList);
      setApiInfo(info);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void refreshAll();
    const timer = setInterval(() => {
      void refreshAll();
    }, 3000);
    return () => clearInterval(timer);
  }, [refreshAll]);

  const setBusy = (id: string, val: boolean) => {
    setBusyIds((prev) => ({ ...prev, [id]: val }));
  };

  const handleCreate = async (req: CreateProfileRequest) => {
    await api.createProfile(req);
    await refreshAll();
    pushToast("success", `已创建环境「${req.name}」`);
  };

  const handleUpdate = async (id: string, patch: UpdateProfileRequest) => {
    await api.updateProfile(id, patch);
    await refreshAll();
    pushToast("success", "环境配置已更新");
  };

  const handleDelete = async (id: string) => {
    setBusy(id, true);
    setErrorBanner(null);
    try {
      await api.deleteProfile(id);
      await refreshAll();
      pushToast("info", "环境已删除");
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(id, false);
    }
  };

  const handleStart = async (id: string) => {
    setBusy(id, true);
    setErrorBanner(null);
    try {
      await api.startProfile(id, { enable_cdp: true });
      await refreshAll();
      pushToast("success", "浏览器实例已启动");
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(id, false);
    }
  };

  const handleStop = async (id: string) => {
    setBusy(id, true);
    setErrorBanner(null);
    try {
      await api.stopProfile(id);
      await refreshAll();
      pushToast("info", "浏览器实例已停止");
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(id, false);
    }
  };

  const handleCloneProfile = async (id: string) => {
    setBusy(id, true);
    setErrorBanner(null);
    try {
      const cloned = await api.cloneProfile(id);
      await refreshAll();
      pushToast("success", `已克隆为「${cloned.name}」`);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(id, false);
    }
  };

  const handleSaveAsTemplate = (p: ProfileWithStatus) => {
    setEditingTpl(null);
    setPrefillTpl({
      name: `${p.name} 模板`,
      description: p.notes || `源自 ${p.name}`,
      group_name: p.group_name,
      os: p.fingerprint.os,
      timezone: p.fingerprint.timezone,
      languages: p.fingerprint.languages,
      webrtc_mode: p.fingerprint.webrtc_mode,
      canvas_mode: p.fingerprint.canvas_mode,
      audio_mode: p.fingerprint.audio_mode,
      client_rects_mode: p.fingerprint.client_rects_mode,
      proxy: { ...p.proxy },
      kernel_id: p.kernel_id,
      start_url: p.start_url,
    });
    setTplModalOpen(true);
  };

  const handleQuickCreateFromTemplate = async (tpl: ProfileTemplate) => {
    setBusyTemplateId(tpl.id);
    setErrorBanner(null);
    try {
      const created = await api.createProfileFromTemplate(tpl.id);
      await refreshAll();
      setTab("profiles");
      pushToast("success", `已基于模板创建「${created.name}」`);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyTemplateId(null);
    }
  };

  const handleApplyTemplateToNew = (tpl: ProfileTemplate) => {
    setEditing(null);
    setInitialTemplate(tpl);
    setModalOpen(true);
  };

  const handleCreateTemplate = async (req: CreateTemplateRequest) => {
    await api.createTemplate(req);
    await refreshAll();
    pushToast("success", `已保存模板「${req.name}」`);
  };

  const handleUpdateTemplate = async (id: string, patch: UpdateTemplateRequest) => {
    await api.updateTemplate(id, patch);
    await refreshAll();
    pushToast("success", "模板已更新");
  };

  const handleDeleteTemplate = async (id: string) => {
    setErrorBanner(null);
    try {
      await api.deleteTemplate(id);
      await refreshAll();
      pushToast("info", "模板已删除");
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  };

  const handleCopyCdp = async (ws: string) => {
    await navigator.clipboard.writeText(ws);
    pushToast("success", "已复制 CDP wsEndpoint");
  };

  const handleRescanKernels = async () => {
    const list = await api.rescanKernels();
    setKernels(list);
    pushToast("info", `已扫描到 ${list.length} 个内核`);
  };

  const handleAddKernel = async (req: AddKernelRequest) => {
    await api.addKernel(req);
    const list = await api.listKernels();
    setKernels(list);
    pushToast("success", `已导入内核「${req.name}」`);
  };

  const handleSetDefaultKernel = async (id: string) => {
    await api.setDefaultKernel(id);
    const list = await api.listKernels();
    setKernels(list);
    pushToast("success", "默认内核已更新");
  };

  const handleDeleteKernel = async (id: string) => {
    await api.deleteKernel(id);
    const list = await api.listKernels();
    setKernels(list);
    pushToast("info", "内核已移除");
  };

  return (
    <div className="flex h-screen overflow-hidden bg-[#010102] text-[#f7f8f8]">
      <Sidebar
        activeTab={tab}
        onSelectTab={setTab}
        apiInfo={apiInfo}
        profileCount={profiles.length}
        templateCount={templates.length}
        kernelCount={kernels.length}
      />

      <main className="flex-1 flex flex-col min-w-0 p-6 gap-4 overflow-hidden">
        {errorBanner && (
          <div className="flex items-center justify-between px-3.5 py-2 rounded-lg text-[12px] bg-[#e5484d]/15 border border-[#e5484d]/40 text-[#ffb3b5]">
            <span>{errorBanner}</span>
            <button
              type="button"
              onClick={() => setErrorBanner(null)}
              className="text-xs underline cursor-pointer"
            >
              关闭
            </button>
          </div>
        )}

        {tab === "profiles" && (
          <ProfileTable
            profiles={profiles}
            templates={templates}
            busyIds={busyIds}
            onCreateClick={() => {
              setEditing(null);
              setInitialTemplate(null);
              setModalOpen(true);
            }}
            onEditClick={(p) => {
              setEditing(p);
              setInitialTemplate(null);
              setModalOpen(true);
            }}
            onDeleteClick={(id) => void handleDelete(id)}
            onStartClick={(id) => void handleStart(id)}
            onStopClick={(id) => void handleStop(id)}
            onCloneClick={(id) => void handleCloneProfile(id)}
            onSaveAsTemplateClick={handleSaveAsTemplate}
            onQuickCreateFromTemplate={(tpl) =>
              void handleQuickCreateFromTemplate(tpl)
            }
            onApplyTemplateToNew={handleApplyTemplateToNew}
            onCopyCdp={(ws) => void handleCopyCdp(ws)}
          />
        )}

        {tab === "templates" && (
          <TemplateView
            templates={templates}
            busyId={busyTemplateId}
            onCreateTemplateClick={() => {
              setEditingTpl(null);
              setPrefillTpl(null);
              setTplModalOpen(true);
            }}
            onEditTemplateClick={(tpl) => {
              setEditingTpl(tpl);
              setPrefillTpl(null);
              setTplModalOpen(true);
            }}
            onDeleteTemplateClick={(id) => void handleDeleteTemplate(id)}
            onQuickCreateProfile={(tpl) =>
              void handleQuickCreateFromTemplate(tpl)
            }
            onApplyToNewProfile={handleApplyTemplateToNew}
          />
        )}

        {tab === "kernels" && (
          <KernelView
            kernels={kernels}
            onRescan={handleRescanKernels}
            onAddKernel={handleAddKernel}
            onSetDefault={handleSetDefaultKernel}
            onDelete={handleDeleteKernel}
            onReloadKernels={async () => {
              const list = await api.listKernels();
              setKernels(list);
              pushToast("success", "已加载新安装的内核");
            }}
          />
        )}
      </main>

      <ProfileModal
        open={modalOpen}
        editing={editing}
        templates={templates}
        initialTemplate={initialTemplate}
        kernels={kernels}
        onClose={() => {
          setModalOpen(false);
          setInitialTemplate(null);
        }}
        onSaveCreate={handleCreate}
        onSaveUpdate={handleUpdate}
      />

      <TemplateModal
        open={tplModalOpen}
        editing={editingTpl}
        prefill={prefillTpl}
        kernels={kernels}
        onClose={() => {
          setTplModalOpen(false);
          setPrefillTpl(null);
        }}
        onCreate={handleCreateTemplate}
        onUpdate={handleUpdateTemplate}
      />

      <ToastContainer
        items={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </div>
  );
}

export default App;
