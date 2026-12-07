import {
  lazy,
  memo,
  Suspense,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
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

function isSameProfile(a: ProfileWithStatus, b: Profile): boolean {
  return (
    a.id === b.id &&
    a.sync_version === b.sync_version &&
    a.updated_at === b.updated_at
  );
}

function isSameRuntime(a: RuntimeProfileStatus, b: RuntimeProfileStatus): boolean {
  return (
    a.profile_id === b.profile_id &&
    a.running === b.running &&
    a.pid === b.pid &&
    a.local_proxy_port === b.local_proxy_port &&
    a.cdp_port === b.cdp_port &&
    a.ws_endpoint === b.ws_endpoint &&
    a.started_at === b.started_at
  );
}

function mergeProfilesPreservingRefs(
  prev: ProfileWithStatus[],
  next: ProfileWithStatus[]
): ProfileWithStatus[] {
  if (prev.length === 0) return next;
  const prevMap = new Map(prev.map((p) => [p.id, p]));
  let allSame = prev.length === next.length;
  const merged = next.map((item, idx) => {
    const old = prevMap.get(item.id);
    if (old && isSameProfile(old, item) && isSameRuntime(old.runtime, item.runtime)) {
      if (prev[idx] !== old) allSame = false;
      return old;
    }
    allSame = false;
    return item;
  });
  return allSame ? prev : merged;
}

const FrozenWhenHidden = memo(
  function FrozenWhenHidden({
    children,
  }: {
    active: boolean;
    children: React.ReactNode;
  }) {
    return <>{children}</>;
  },
  (prev, next) => !prev.active && !next.active
);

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

  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastSeq = useRef(1);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const profilesRef = useRef(profiles);
  profilesRef.current = profiles;
  const templatesRef = useRef(templates);
  templatesRef.current = templates;
  const apiUrlRef = useRef(apiInfo?.api_url);
  apiUrlRef.current = apiInfo?.api_url;
  const confirmDeleteRef = useRef(confirmDelete);
  confirmDeleteRef.current = confirmDelete;
  const deletingBusyRef = useRef(deletingBusy);
  deletingBusyRef.current = deletingBusy;

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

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
      setProfiles((prev) => {
        const merged = mergeProfilesPreservingRefs(prev, pList);
        if (merged !== prev) {
          syncRunningCount(merged);
        }
        return merged;
      });
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  }, [syncRunningCount]);

  const upsertProfile = useCallback(
    (created: Profile) => {
      setProfiles((prev) => {
        const existing = prev.find((p) => p.id === created.id);
        if (existing && isSameProfile(existing, created)) {
          return prev;
        }
        const item = toProfileWithStatus(created, existing?.runtime);
        const next = [item, ...prev.filter((p) => p.id !== created.id)];
        syncRunningCount(next);
        return next;
      });
    },
    [syncRunningCount]
  );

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
              const target = prev.find((p) => p.id === ev.status.profile_id);
              if (target && isSameRuntime(target.runtime, ev.status)) {
                return prev;
              }
              const next = prev.map((p) =>
                p.id === ev.status.profile_id ? { ...p, runtime: ev.status } : p
              );
              syncRunningCount(next);
              return next;
            });
          } else if (ev.type === "profile_stopped") {
            setProfiles((prev) => {
              const target = prev.find((p) => p.id === ev.profile_id);
              if (!target || !target.runtime.running) {
                return prev;
              }
              const next = prev.map((p) =>
                p.id === ev.profile_id
                  ? { ...p, runtime: stoppedRuntime(ev.profile_id) }
                  : p
              );
              syncRunningCount(next);
              return next;
            });
          } else if (ev.type === "profile_upserted") {
            upsertProfile(ev.profile);
          } else if (ev.type === "profile_deleted") {
            setProfiles((prev) => {
              if (!prev.some((p) => p.id === ev.profile_id)) return prev;
              const next = prev.filter((p) => p.id !== ev.profile_id);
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
  }, [refreshAll, refreshProfilesOnly, syncRunningCount, upsertProfile]);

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

  const handleCreate = useCallback(
    async (req: CreateProfileRequest) => {
      const created = await api.createProfile(req);
      upsertProfile(created);
      pushToast("success", `已创建环境「${created.name}」`);
    },
    [pushToast, upsertProfile]
  );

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

  const handleCreateAndStart = useCallback(
    async (req: CreateProfileRequest) => {
      const created = await api.createProfile(req);
      upsertProfile(created);
      pushToast("info", `已创建「${created.name}」，正在启动...`);
      void handleStart(created.id);
    },
    [handleStart, pushToast, upsertProfile]
  );

  const handleUpdate = useCallback(
    async (id: string, patch: UpdateProfileRequest) => {
      const updated = await api.updateProfile(id, patch);
      setProfiles((prev) =>
        prev.map((p) => (p.id === id ? toProfileWithStatus(updated, p.runtime) : p))
      );
      pushToast("success", "环境配置已更新");
    },
    [pushToast]
  );

  const handleDeleteConfirmed = useCallback(async () => {
    const target = confirmDeleteRef.current;
    if (!target) return;
    const { ids, label } = target;
    const idSet = new Set(ids);
    const snapshot = profilesRef.current;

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
  }, [pushToast, syncRunningCount]);

  const handleStop = useCallback(
    async (id: string) => {
      const prevRuntime = profilesRef.current.find((p) => p.id === id)?.runtime;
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
    [pushToast, setActionBusy, syncRunningCount]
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
    const runningIds = profilesRef.current
      .filter((p) => p.runtime.running)
      .map((p) => p.id);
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
  }, [pushToast, refreshProfilesOnly, syncRunningCount]);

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

  const handleCreateTemplate = useCallback(
    async (req: CreateTemplateRequest) => {
      const created = await api.createTemplate(req);
      setTemplates((prev) => [created, ...prev.filter((t) => t.id !== created.id)]);
      pushToast("success", `已保存模板「${created.name}」`);
    },
    [pushToast]
  );

  const handleUpdateTemplate = useCallback(
    async (id: string, patch: UpdateTemplateRequest) => {
      const updated = await api.updateTemplate(id, patch);
      setTemplates((prev) => prev.map((t) => (t.id === id ? updated : t)));
      pushToast("success", "模板已更新");
    },
    [pushToast]
  );

  const handleDeleteTemplate = useCallback(
    async (id: string) => {
      setErrorBanner(null);
      const snapshot = templatesRef.current;
      setTemplates((prev) => prev.filter((t) => t.id !== id));
      try {
        await api.deleteTemplate(id);
        pushToast("info", "模板已删除");
      } catch (e) {
        setTemplates(snapshot);
        setErrorBanner(e instanceof Error ? e.message : String(e));
      }
    },
    [pushToast]
  );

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

  const handleAddKernel = useCallback(
    async (req: AddKernelRequest) => {
      const created = await api.addKernel(req);
      setKernels((prev) => {
        const base = created.is_default
          ? prev.map((k) => ({ ...k, is_default: false }))
          : prev;
        return [created, ...base.filter((k) => k.id !== created.id)];
      });
      pushToast("success", `已导入内核「${req.name}」`);
    },
    [pushToast]
  );

  const handleSetDefaultKernel = useCallback(
    async (id: string) => {
      setKernels((prev) => prev.map((k) => ({ ...k, is_default: k.id === id })));
      await api.setDefaultKernel(id);
      pushToast("success", "默认内核已更新");
    },
    [pushToast]
  );

  const handleDeleteKernel = useCallback(
    async (id: string) => {
      setKernels((prev) => prev.filter((k) => k.id !== id));
      await api.deleteKernel(id);
      pushToast("info", "内核已移除");
    },
    [pushToast]
  );

  const handleReloadKernels = useCallback(async () => {
    const list = await api.listKernels();
    setKernels(list);
    pushToast("success", "已加载新安装的内核");
  }, [pushToast]);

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

  const closeProfileModal = useCallback(() => {
    setModalOpen(false);
    setInitialTemplate(null);
  }, []);

  const openCreateTemplateModal = useCallback(() => {
    setEditingTpl(null);
    setPrefillTpl(null);
    setTplModalOpen(true);
  }, []);

  const openEditTemplateModal = useCallback((tpl: ProfileTemplate) => {
    setEditingTpl(tpl);
    setPrefillTpl(null);
    setTplModalOpen(true);
  }, []);

  const closeTemplateModal = useCallback(() => {
    setTplModalOpen(false);
    setPrefillTpl(null);
  }, []);

  const openCommandPalette = useCallback(() => {
    setPaletteOpen(true);
  }, []);

  const closeCommandPalette = useCallback(() => {
    setPaletteOpen(false);
  }, []);

  const handleDeleteRequest = useCallback((ids: string[], label: string) => {
    setConfirmDelete({ ids, label });
  }, []);

  const closeConfirmDialog = useCallback(() => {
    if (!deletingBusyRef.current) {
      setConfirmDelete(null);
    }
  }, []);

  const handleCopyApi = useCallback(() => {
    const url = apiUrlRef.current;
    if (url) {
      void navigator.clipboard.writeText(url);
      pushToast("success", "已复制 Local API 地址");
    }
  }, [pushToast]);

  const clearErrorBanner = useCallback(() => {
    setErrorBanner(null);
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
        onOpenCommandPalette={openCommandPalette}
        onStopAll={handleStopAll}
      />

      <main className="flex-1 flex flex-col min-w-0 p-6 gap-4 overflow-hidden">
        {errorBanner && (
          <div className="flex items-center justify-between px-3.5 py-2 rounded-lg text-[12px] bg-[#e5484d]/15 border border-[#e5484d]/40 text-[#ffb3b5] shrink-0">
            <span>{errorBanner}</span>
            <button
              type="button"
              onClick={clearErrorBanner}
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
            <FrozenWhenHidden active={tab === "profiles"}>
              <ProfileTable
                loading={loading}
                profiles={profiles}
                templates={templates}
                busyActions={busyActions}
                searchInputRef={searchInputRef}
                onCreateClick={openCreateModal}
                onEditClick={openEditModal}
                onDeleteRequest={handleDeleteRequest}
                onStartClick={handleStart}
                onStopClick={handleStop}
                onBatchStart={handleBatchStart}
                onBatchStop={handleBatchStop}
                onStopAllClick={handleStopAll}
                onCloneClick={handleCloneProfile}
                onSaveAsTemplateClick={handleSaveAsTemplate}
                onQuickCreateFromTemplate={handleQuickCreateFromTemplate}
                onApplyTemplateToNew={handleApplyTemplateToNew}
                onCopyCdp={handleCopyCdp}
                onOpenCommandPalette={openCommandPalette}
              />
            </FrozenWhenHidden>
          </div>

          <div
            className="veil-tab-panel"
            data-active={tab === "templates"}
            aria-hidden={tab !== "templates"}
            inert={tab !== "templates"}
          >
            <FrozenWhenHidden active={tab === "templates"}>
              <TemplateView
                templates={templates}
                busyId={busyTemplateId}
                onCreateTemplateClick={openCreateTemplateModal}
                onEditTemplateClick={openEditTemplateModal}
                onDeleteTemplateClick={handleDeleteTemplate}
                onQuickCreateProfile={handleQuickCreateFromTemplate}
                onApplyToNewProfile={handleApplyTemplateToNew}
              />
            </FrozenWhenHidden>
          </div>

          <div
            className="veil-tab-panel"
            data-active={tab === "kernels"}
            aria-hidden={tab !== "kernels"}
            inert={tab !== "kernels"}
          >
            <FrozenWhenHidden active={tab === "kernels"}>
              <KernelView
                kernels={kernels}
                onRescan={handleRescanKernels}
                onAddKernel={handleAddKernel}
                onSetDefault={handleSetDefaultKernel}
                onDelete={handleDeleteKernel}
                onReloadKernels={handleReloadKernels}
              />
            </FrozenWhenHidden>
          </div>
        </div>
      </main>

      <Suspense fallback={null}>
        {modalOpen && (
          <ProfileModal
            open={modalOpen}
            editing={editing}
            templates={templates}
            initialTemplate={initialTemplate}
            kernels={kernels}
            onClose={closeProfileModal}
            onSaveCreate={handleCreate}
            onSaveCreateAndStart={handleCreateAndStart}
            onSaveUpdate={handleUpdate}
          />
        )}

        {tplModalOpen && (
          <TemplateModal
            open={tplModalOpen}
            editing={editingTpl}
            prefill={prefillTpl}
            kernels={kernels}
            onClose={closeTemplateModal}
            onCreate={handleCreateTemplate}
            onUpdate={handleUpdateTemplate}
          />
        )}

        {paletteOpen && (
          <CommandPalette
            open={paletteOpen}
            profiles={profiles}
            templates={templates}
            runningCount={runningCount}
            apiUrl={apiInfo?.api_url ?? "http://127.0.0.1:47890"}
            onClose={closeCommandPalette}
            onCreateProfile={openCreateModal}
            onStartProfile={handleStart}
            onStopProfile={handleStop}
            onEditProfile={openEditModal}
            onCopyCdp={handleCopyCdp}
            onStopAll={handleStopAll}
            onQuickCreateTemplate={handleQuickCreateFromTemplate}
            onSwitchTab={setTab}
            onRescanKernels={handleRescanKernels}
            onCopyApi={handleCopyApi}
          />
        )}

        {confirmDelete !== null && (
          <ConfirmDialog
            open={confirmDelete !== null}
            title="确认删除环境"
            description={
              confirmDelete
                ? `即将永久删除${confirmDelete.label}及其隔离用户数据目录（若正在运行会先自动停止）。此操作不可恢复。`
                : ""
            }
            busy={deletingBusy}
            onCancel={closeConfirmDialog}
            onConfirm={handleDeleteConfirmed}
          />
        )}
      </Suspense>

      <ToastContainer items={toasts} onDismiss={dismissToast} />
    </div>
  );
}

export default App;
