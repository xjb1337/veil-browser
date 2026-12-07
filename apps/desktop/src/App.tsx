import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { KernelView } from "./components/KernelView";
import { ProfileTable } from "./components/ProfileTable";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { TemplateView } from "./components/TemplateView";
import { ToastContainer, type ToastItem } from "./components/Toast";
import { api, isTauriRuntime } from "./lib/api";
import type {
  AddKernelRequest,
  ApiInfo,
  BusyAction,
  CreateProfileRequest,
  CreateTemplateRequest,
  KernelEntry,
  Profile,
  ProfileTemplate,
  ProfileWithStatus,
  RuntimeProfileStatus,
  UpdateProfileRequest,
  UpdateTemplateRequest,
} from "./types";

const ProfileModal = lazy(() =>
  import("./components/ProfileModal").then((m) => ({ default: m.ProfileModal }))
);
const TemplateModal = lazy(() =>
  import("./components/TemplateModal").then((m) => ({ default: m.TemplateModal }))
);
const CommandPalette = lazy(() =>
  import("./components/CommandPalette").then((m) => ({ default: m.CommandPalette }))
);
const ConfirmDialog = lazy(() =>
  import("./components/ConfirmDialog").then((m) => ({ default: m.ConfirmDialog }))
);

function stoppedRuntime(profileId: string): RuntimeProfileStatus {
  return {
    profile_id: profileId,
    running: false,
    pid: null,
    local_proxy_port: null,
    cdp_port: null,
    ws_endpoint: null,
    started_at: null,
  };
}

function toProfileWithStatus(
  profile: Profile,
  runtime?: RuntimeProfileStatus
): ProfileWithStatus {
  return {
    ...profile,
    runtime: runtime ?? stoppedRuntime(profile.id),
  };
}

export function App() {
  const [tab, setTab] = useState<NavTab>("profiles");
  const [loading, setLoading] = useState(true);
  const [profiles, setProfiles] = useState<ProfileWithStatus[]>([]);
  const [templates, setTemplates] = useState<ProfileTemplate[]>([]);
  const [kernels, setKernels] = useState<KernelEntry[]>([]);
  const [apiInfo, setApiInfo] = useState<ApiInfo | null>(null);
  const [busyActions, setBusyActions] = useState<Record<string, BusyAction | undefined>>({});
  const [busyTemplateId, setBusyTemplateId] = useState<string | null>(null);

  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<ProfileWithStatus | null>(null);
  const [initialTemplate, setInitialTemplate] = useState<ProfileTemplate | null>(null);

  const [tplModalOpen, setTplModalOpen] = useState(false);
  const [editingTpl, setEditingTpl] = useState<ProfileTemplate | null>(null);
  const [prefillTpl, setPrefillTpl] = useState<CreateTemplateRequest | null>(null);

  const [paletteOpen, setPaletteOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<{
    ids: string[];
    label: string;
  } | null>(null);
  const [deletingBusy, setDeletingBusy] = useState(false);
  const [mountedModals, setMountedModals] = useState({
    profile: false,
    template: false,
    palette: false,
    confirm: false,
  });

  useEffect(() => {
    setMountedModals((prev) => {
      const nextProfile = prev.profile || modalOpen;
      const nextTemplate = prev.template || tplModalOpen;
      const nextPalette = prev.palette || paletteOpen;
      const nextConfirm = prev.confirm || confirmDelete !== null;
      if (
        nextProfile === prev.profile &&
        nextTemplate === prev.template &&
        nextPalette === prev.palette &&
        nextConfirm === prev.confirm
      ) {
        return prev;
      }
      return {
        profile: nextProfile,
        template: nextTemplate,
        palette: nextPalette,
        confirm: nextConfirm,
      };
    });
  }, [modalOpen, tplModalOpen, paletteOpen, confirmDelete]);

  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastSeq = useRef(1);
  const searchInputRef = useRef<HTMLInputElement>(null);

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

  const setActionBusy = useCallback((id: string, action?: BusyAction) => {
    setBusyActions((prev) => {
      if (!action) {
        const { [id]: _, ...rest } = prev;
        return rest;
      }
      return { ...prev, [id]: action };
    });
  }, []);

  const syncRunningCount = useCallback((nextProfiles: ProfileWithStatus[]) => {
    const count = nextProfiles.filter((p) => p.runtime.running).length;
    setApiInfo((prev) => (prev ? { ...prev, running_count: count } : prev));
  }, []);

  const refreshAll = useCallback(async () => {
    try {
      const boot = await api.bootstrapState();
      setProfiles(boot.profiles);
      setTemplates(boot.templates);
      setKernels(boot.kernels);
      setApiInfo(boot.api_info);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  const refreshProfilesOnly = useCallback(async () => {
    try {
      const pList = await api.listProfiles();
      setProfiles(pList);
      syncRunningCount(pList);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  }, [syncRunningCount]);

  // Initial single-call bootstrap + live Tauri push events (fallback poll only in browser mode)
  useEffect(() => {
    void refreshAll();

    if (isTauriRuntime()) {
      let unlisten: (() => void) | undefined;
      let cancelled = false;

      void api
        .subscribeEvents((ev) => {
          if (ev.type === "profile_started") {
            setProfiles((prev) => {
              const next = prev.map((p) =>
                p.id === ev.status.profile_id ? { ...p, runtime: ev.status } : p
              );
              syncRunningCount(next);
              return next;
            });
          } else if (ev.type === "profile_stopped") {
            setProfiles((prev) => {
              const next = prev.map((p) =>
                p.id === ev.profile_id
                  ? { ...p, runtime: stoppedRuntime(ev.profile_id) }
                  : p
              );
              syncRunningCount(next);
              return next;
            });
          } else if (ev.type === "profiles_changed") {
            void refreshProfilesOnly();
          } else if (ev.type === "templates_changed") {
            void api.listTemplates().then(setTemplates);
          } else if (ev.type === "kernels_changed") {
            void api.listKernels().then(setKernels);
          }
        })
        .then((fn) => {
          if (cancelled) fn();
          else unlisten = fn;
        });

      return () => {
        cancelled = true;
        unlisten?.();
      };
    }

    const timer = setInterval(() => {
      if (document.visibilityState === "visible") {
        void refreshProfilesOnly();
      }
    }, 10000);
    return () => clearInterval(timer);
  }, [refreshAll, refreshProfilesOnly, syncRunningCount]);

  // Global keyboard shortcuts (Ctrl+K, /, N, 1/2/3)
  const anyModalOpen = modalOpen || tplModalOpen || paletteOpen || confirmDelete !== null;
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((prev) => !prev);
        return;
      }

      if (anyModalOpen) return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName;
      if (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        target?.isContentEditable
      ) {
        return;
      }

      if (e.key === "/") {
        e.preventDefault();
        setTab("profiles");
        requestAnimationFrame(() => searchInputRef.current?.focus());
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "n" || e.key === "N")) {
        e.preventDefault();
        setEditing(null);
        setInitialTemplate(null);
        setModalOpen(true);
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key === "1") {
        setTab("profiles");
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key === "2") {
        setTab("templates");
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key === "3") {
        setTab("kernels");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [anyModalOpen]);

  const upsertProfile = useCallback(
    (created: Profile) => {
      setProfiles((prev) => {
        const existing = prev.find((p) => p.id === created.id);
        const item = toProfileWithStatus(created, existing?.runtime);
        const next = [item, ...prev.filter((p) => p.id !== created.id)];
        syncRunningCount(next);
        return next;
      });
    },
    [syncRunningCount]
  );

  const handleCreate = async (req: CreateProfileRequest) => {
    const created = await api.createProfile(req);
    upsertProfile(created);
    pushToast("success", `已创建环境「${created.name}」`);
  };

  const handleStart = useCallback(
    async (id: string) => {
      setActionBusy(id, "starting");
      setErrorBanner(null);
      try {
        const status = await api.startProfile(id, { enable_cdp: true });
        setProfiles((prev) => {
          const next = prev.map((p) => (p.id === id ? { ...p, runtime: status } : p));
          syncRunningCount(next);
          return next;
        });
        pushToast("success", "浏览器实例已启动");
      } catch (e) {
        setErrorBanner(e instanceof Error ? e.message : String(e));
      } finally {
        setActionBusy(id, undefined);
      }
    },
    [pushToast, setActionBusy, syncRunningCount]
  );

  const handleCreateAndStart = async (req: CreateProfileRequest) => {
    const created = await api.createProfile(req);
    upsertProfile(created);
    pushToast("info", `已创建「${created.name}」，正在启动...`);
    void handleStart(created.id);
  };

  const handleUpdate = async (id: string, patch: UpdateProfileRequest) => {
    const updated = await api.updateProfile(id, patch);
    setProfiles((prev) =>
      prev.map((p) => (p.id === id ? toProfileWithStatus(updated, p.runtime) : p))
    );
    pushToast("success", "环境配置已更新");
  };

  const handleDeleteConfirmed = async () => {
    if (!confirmDelete) return;
    const { ids, label } = confirmDelete;
    const idSet = new Set(ids);
    const snapshot = profiles;

    setDeletingBusy(true);
    setErrorBanner(null);
    // Optimistic removal
    setProfiles((prev) => {
      const next = prev.filter((p) => !idSet.has(p.id));
      syncRunningCount(next);
      return next;
    });

    try {
      await Promise.all(ids.map((id) => api.deleteProfile(id)));
      setConfirmDelete(null);
      pushToast(
        "info",
        ids.length > 1 ? `已删除 ${ids.length} 个环境` : `已删除${label}`
      );
    } catch (e) {
      setProfiles(snapshot);
      syncRunningCount(snapshot);
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setDeletingBusy(false);
    }
  };

  const handleStop = useCallback(
    async (id: string) => {
      const prevRuntime = profiles.find((p) => p.id === id)?.runtime;
      setActionBusy(id, "stopping");
      setErrorBanner(null);
      // Optimistic stopped state
      setProfiles((prev) => {
        const next = prev.map((p) =>
          p.id === id ? { ...p, runtime: stoppedRuntime(id) } : p
        );
        syncRunningCount(next);
        return next;
      });
      try {
        await api.stopProfile(id);
        pushToast("info", "浏览器实例已停止");
      } catch (e) {
        if (prevRuntime) {
          setProfiles((prev) => {
            const next = prev.map((p) =>
              p.id === id ? { ...p, runtime: prevRuntime } : p
            );
            syncRunningCount(next);
            return next;
          });
        }
        setErrorBanner(e instanceof Error ? e.message : String(e));
      } finally {
        setActionBusy(id, undefined);
      }
    },
    [profiles, pushToast, setActionBusy, syncRunningCount]
  );

  const handleBatchStart = useCallback(
    async (ids: string[]) => {
      if (ids.length === 0) return;
      for (const id of ids) setActionBusy(id, "starting");
      setErrorBanner(null);
      try {
        const results = await api.batchStartProfiles(ids, { enable_cdp: true });
        const statusMap = new Map<string, RuntimeProfileStatus>();
        const errors: string[] = [];
        for (const r of results) {
          if (r.status) statusMap.set(r.profile_id, r.status);
          else if (r.error) errors.push(r.error);
        }
        setProfiles((prev) => {
          const next = prev.map((p) => {
            const st = statusMap.get(p.id);
            return st ? { ...p, runtime: st } : p;
          });
          syncRunningCount(next);
          return next;
        });
        if (errors.length > 0) {
          setErrorBanner(`部分启动失败: ${errors[0]}`);
        }
        if (statusMap.size > 0) {
          pushToast("success", `已启动 ${statusMap.size} 个实例`);
        }
      } catch (e) {
        setErrorBanner(e instanceof Error ? e.message : String(e));
      } finally {
        for (const id of ids) setActionBusy(id, undefined);
      }
    },
    [pushToast, setActionBusy, syncRunningCount]
  );

  const handleBatchStop = useCallback(
    async (ids: string[]) => {
      if (ids.length === 0) return;
      const idSet = new Set(ids);
      for (const id of ids) setActionBusy(id, "stopping");
      setErrorBanner(null);
      setProfiles((prev) => {
        const next = prev.map((p) =>
          idSet.has(p.id) ? { ...p, runtime: stoppedRuntime(p.id) } : p
        );
        syncRunningCount(next);
        return next;
      });
      try {
        await api.batchStopProfiles(ids);
        pushToast("info", `已停止 ${ids.length} 个实例`);
      } catch (e) {
        await refreshProfilesOnly();
        setErrorBanner(e instanceof Error ? e.message : String(e));
      } finally {
        for (const id of ids) setActionBusy(id, undefined);
      }
    },
    [pushToast, refreshProfilesOnly, setActionBusy, syncRunningCount]
  );

  const handleStopAll = useCallback(async () => {
    const runningIds = profiles.filter((p) => p.runtime.running).map((p) => p.id);
    if (runningIds.length === 0) return;
    setProfiles((prev) => {
      const next = prev.map((p) =>
        p.runtime.running ? { ...p, runtime: stoppedRuntime(p.id) } : p
      );
      syncRunningCount(next);
      return next;
    });
    try {
      const count = await api.stopAllProfiles();
      pushToast("info", `已停止全部 ${count} 个实例`);
    } catch (e) {
      await refreshProfilesOnly();
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  }, [profiles, pushToast, refreshProfilesOnly, syncRunningCount]);

  const handleCloneProfile = useCallback(
    async (id: string) => {
      setActionBusy(id, "cloning");
      setErrorBanner(null);
      try {
        const cloned = await api.cloneProfile(id);
        upsertProfile(cloned);
        pushToast("success", `已克隆为「${cloned.name}」`);
      } catch (e) {
        setErrorBanner(e instanceof Error ? e.message : String(e));
      } finally {
        setActionBusy(id, undefined);
      }
    },
    [pushToast, setActionBusy, upsertProfile]
  );

  const handleSaveAsTemplate = useCallback((p: ProfileWithStatus) => {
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
  }, []);

  const handleQuickCreateFromTemplate = useCallback(
    async (tpl: ProfileTemplate) => {
      setBusyTemplateId(tpl.id);
      setErrorBanner(null);
      try {
        const created = await api.createProfileFromTemplate(tpl.id);
        upsertProfile(created);
        setTab("profiles");
        pushToast("success", `已基于模板创建「${created.name}」`);
      } catch (e) {
        setErrorBanner(e instanceof Error ? e.message : String(e));
      } finally {
        setBusyTemplateId(null);
      }
    },
    [pushToast, upsertProfile]
  );

  const handleApplyTemplateToNew = useCallback((tpl: ProfileTemplate) => {
    setEditing(null);
    setInitialTemplate(tpl);
    setModalOpen(true);
  }, []);

  const handleCreateTemplate = async (req: CreateTemplateRequest) => {
    const created = await api.createTemplate(req);
    setTemplates((prev) => [created, ...prev.filter((t) => t.id !== created.id)]);
    pushToast("success", `已保存模板「${created.name}」`);
  };

  const handleUpdateTemplate = async (id: string, patch: UpdateTemplateRequest) => {
    const updated = await api.updateTemplate(id, patch);
    setTemplates((prev) => prev.map((t) => (t.id === id ? updated : t)));
    pushToast("success", "模板已更新");
  };

  const handleDeleteTemplate = async (id: string) => {
    setErrorBanner(null);
    const snapshot = templates;
    setTemplates((prev) => prev.filter((t) => t.id !== id));
    try {
      await api.deleteTemplate(id);
      pushToast("info", "模板已删除");
    } catch (e) {
      setTemplates(snapshot);
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  };

  const handleCopyCdp = useCallback(
    async (ws: string) => {
      await navigator.clipboard.writeText(ws);
      pushToast("success", "已复制 CDP wsEndpoint");
    },
    [pushToast]
  );

  const handleRescanKernels = useCallback(async () => {
    const list = await api.rescanKernels();
    setKernels(list);
    pushToast("info", `已扫描到 ${list.length} 个内核`);
  }, [pushToast]);

  const handleAddKernel = async (req: AddKernelRequest) => {
    const created = await api.addKernel(req);
    setKernels((prev) => {
      const base = created.is_default
        ? prev.map((k) => ({ ...k, is_default: false }))
        : prev;
      return [created, ...base.filter((k) => k.id !== created.id)];
    });
    pushToast("success", `已导入内核「${req.name}」`);
  };

  const handleSetDefaultKernel = async (id: string) => {
    setKernels((prev) => prev.map((k) => ({ ...k, is_default: k.id === id })));
    await api.setDefaultKernel(id);
    pushToast("success", "默认内核已更新");
  };

  const handleDeleteKernel = async (id: string) => {
    setKernels((prev) => prev.filter((k) => k.id !== id));
    await api.deleteKernel(id);
    pushToast("info", "内核已移除");
  };

  const runningCount = useMemo(
    () => profiles.filter((p) => p.runtime.running).length,
    [profiles]
  );

  const openCreateModal = useCallback(() => {
    setEditing(null);
    setInitialTemplate(null);
    setModalOpen(true);
  }, []);

  const openEditModal = useCallback((p: ProfileWithStatus) => {
    setEditing(p);
    setInitialTemplate(null);
    setModalOpen(true);
  }, []);

  const handleDeleteRequest = useCallback((ids: string[], label: string) => {
    setConfirmDelete({ ids, label });
  }, []);

  return (
    <div className="flex h-screen overflow-hidden bg-[#010102] text-[#f7f8f8]">
      <Sidebar
        activeTab={tab}
        onSelectTab={setTab}
        apiInfo={apiInfo}
        profileCount={profiles.length}
        templateCount={templates.length}
        kernelCount={kernels.length}
        onOpenCommandPalette={() => setPaletteOpen(true)}
        onStopAll={() => void handleStopAll()}
      />

      <main className="flex-1 flex flex-col min-w-0 p-6 gap-4 overflow-hidden">
        {errorBanner && (
          <div className="flex items-center justify-between px-3.5 py-2 rounded-lg text-[12px] bg-[#e5484d]/15 border border-[#e5484d]/40 text-[#ffb3b5] shrink-0">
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

        <div className="relative flex-1 min-h-0">
          <div
            className="veil-tab-panel"
            data-active={tab === "profiles"}
            aria-hidden={tab !== "profiles"}
            inert={tab !== "profiles"}
          >
          <ProfileTable
            loading={loading}
            profiles={profiles}
            templates={templates}
            busyActions={busyActions}
            searchInputRef={searchInputRef}
            onCreateClick={openCreateModal}
            onEditClick={openEditModal}
            onDeleteRequest={handleDeleteRequest}
            onStartClick={(id) => void handleStart(id)}
            onStopClick={(id) => void handleStop(id)}
            onBatchStart={(ids) => void handleBatchStart(ids)}
            onBatchStop={(ids) => void handleBatchStop(ids)}
            onStopAllClick={() => void handleStopAll()}
            onCloneClick={(id) => void handleCloneProfile(id)}
            onSaveAsTemplateClick={handleSaveAsTemplate}
            onQuickCreateFromTemplate={(tpl) =>
              void handleQuickCreateFromTemplate(tpl)
            }
            onApplyTemplateToNew={handleApplyTemplateToNew}
            onCopyCdp={(ws) => void handleCopyCdp(ws)}
            onOpenCommandPalette={() => setPaletteOpen(true)}
          />
        </div>

          <div
            className="veil-tab-panel"
            data-active={tab === "templates"}
            aria-hidden={tab !== "templates"}
            inert={tab !== "templates"}
          >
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
        </div>

          <div
            className="veil-tab-panel"
            data-active={tab === "kernels"}
            aria-hidden={tab !== "kernels"}
            inert={tab !== "kernels"}
          >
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
          </div>
        </div>
      </main>

      <Suspense fallback={null}>
        {(mountedModals.profile || modalOpen) && (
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
            onSaveCreateAndStart={handleCreateAndStart}
            onSaveUpdate={handleUpdate}
          />
        )}

        {(mountedModals.template || tplModalOpen) && (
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
        )}

        {(mountedModals.palette || paletteOpen) && (
          <CommandPalette
            open={paletteOpen}
            profiles={profiles}
            templates={templates}
            runningCount={runningCount}
            apiUrl={apiInfo?.api_url ?? "http://127.0.0.1:47890"}
            onClose={() => setPaletteOpen(false)}
            onCreateProfile={openCreateModal}
            onStartProfile={(id) => void handleStart(id)}
            onStopProfile={(id) => void handleStop(id)}
            onEditProfile={openEditModal}
            onCopyCdp={(ws) => void handleCopyCdp(ws)}
            onStopAll={() => void handleStopAll()}
            onQuickCreateTemplate={(tpl) => void handleQuickCreateFromTemplate(tpl)}
            onSwitchTab={setTab}
            onRescanKernels={() => void handleRescanKernels()}
            onCopyApi={() => {
              if (apiInfo?.api_url) {
                void navigator.clipboard.writeText(apiInfo.api_url);
                pushToast("success", "已复制 Local API 地址");
              }
            }}
          />
        )}

        {(mountedModals.confirm || confirmDelete !== null) && (
          <ConfirmDialog
            open={confirmDelete !== null}
            title="确认删除环境"
            description={
              confirmDelete
                ? `即将永久删除${confirmDelete.label}及其隔离用户数据目录（若正在运行会先自动停止）。此操作不可恢复。`
                : ""
            }
            busy={deletingBusy}
            onCancel={() => {
              if (!deletingBusy) setConfirmDelete(null);
            }}
            onConfirm={() => void handleDeleteConfirmed()}
          />
        )}
      </Suspense>

      <ToastContainer
        items={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </div>
  );
}

export default App;
