import { useState, useEffect, useMemo } from 'react';
import { errMsg, getStats, getSubAccounts, createSubAccount, revokeSubAccount, setSubAccountRole, setSubAccountPermissions, PERMISSIONS, SUB_ROLES, type SubAccount, type SubRole, type StatsData } from '@/lib/api';
import DashboardLayout from '@/components/DashboardLayout';
import { DashboardLoading, ErrorBanner } from '@/components/DashboardUI';
import { Users, Plus, Trash2, Shield, Brain, Crown, AlertTriangle, UserCheck, Lock, X, Check, Minus } from 'lucide-react';
import { useI18nContext } from '@/i18n/useI18n';
import type { TranslationKey } from '@/i18n/translations';

/** 前端权限矩阵展示(与后端 UserRole::can 黄金表一致; 真闸在后端)。
 *  列顺序同 api.ts PERMISSIONS: 读/写/删/子账户/密钥/主题/输出控制/权限编辑 */
const ROLE_MATRIX: Record<SubRole | 'owner', boolean[]> = {
  owner:     [true, true, true, true, true, true, true, true],
  admin:     [true, true, true, true, true, true, true, false],
  developer: [true, true, true, false, true, true, true, false],
  tester:    [true, true, false, false, true, false, false, false],
  viewer:    [true, false, false, false, false, false, false, false],
};
const ROLE_COLORS: Record<string, string> = {
  admin: '#f59e0b', developer: '#3ecfae', tester: '#8b7ec8', viewer: '#6b7280',
};

export default function DashboardSubAccounts() {
  const { t } = useI18nContext();
  const [accounts, setAccounts] = useState<SubAccount[]>([]);
  const [myStats, setMyStats] = useState<StatsData | null>(null);
  const [, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  // 初次加载失败与操作失败分开:加载失败给"重试",且不再同时显示误导性的空状态
  const [loadError, setLoadError] = useState('');
  const [reloadKey, setReloadKey] = useState(0);
  const retryLoad = () => { setLoadError(''); setLoading(true); setReloadKey((k) => k + 1); };
  const [isSubAccount, setIsSubAccount] = useState(false);
  const [showCreate, setShowCreate] = useState(false);
  const [newId, setNewId] = useState('');
  const [newPwd, setNewPwd] = useState('');
  const [creating, setCreating] = useState(false);
  const [notice, setNotice] = useState('');
  const [newRole, setNewRole] = useState<SubRole>('developer');

  useEffect(() => {
    let mounted = true;
    async function load() {
      try {
        const stats = await getStats();
        if (!mounted) return;
        setMyStats(stats);
        if (!stats.is_main_account) {
          setIsSubAccount(true);
          setLoading(false);
          return;
        }
        const accs = await getSubAccounts();
        if (!mounted) return;
        setAccounts(accs);
        setTotal(accs.length);
      } catch (e: unknown) {
        if (mounted) setLoadError(errMsg(e));
      }
      if (mounted) setLoading(false);
    }
    load();
    return () => { mounted = false; };
  }, [reloadKey]);

  async function handleCreate() {
    if (!newId.trim() || !newPwd.trim()) return;
    setCreating(true);
    try {
      await createSubAccount(newId.trim(), newPwd.trim(), newRole);
      setAccounts(prev => [...prev, { user_id: newId.trim(), created_at: Date.now() / 1000, memories_used: 0, plan: myStats?.plan || 'Free', role: newRole }]);
      setNewId(''); setNewPwd(''); setShowCreate(false);
    } catch (e: unknown) {
      setError(errMsg(e));
    }
    setCreating(false);
  }

  async function handleRoleChange(user_id: string, role: SubRole) {
    const roleKeyMap: Record<SubRole, TranslationKey> = { admin: 'dash.sub.roleAdmin', developer: 'dash.sub.roleDeveloper', tester: 'dash.sub.roleTester', viewer: 'dash.sub.roleViewer' };
    if (!confirm(t('dash.sub.changeRoleConfirm').replace('{user}', user_id).replace('{role}', t(roleKeyMap[role])))) return;
    try {
      await setSubAccountRole(user_id, role);
      setAccounts(prev => prev.map(a => a.user_id === user_id ? { ...a, role } : a));
      setNotice(`${t('dash.sub.roleChanged')}: ${user_id} → ${t(roleKeyMap[role])}`);
    } catch (e: unknown) {
      setError(errMsg(e));
    }
  }

  async function handleRevoke(user_id: string) {
    if (!confirm(`${t('dash.sub.revokeConfirmPrefix')} "${user_id}" ${t('dash.sub.revokeConfirmSuffix')}`)) return;
    try {
      await revokeSubAccount(user_id);
      setAccounts(prev => prev.filter(a => a.user_id !== user_id));
    } catch (e: unknown) {
      setError(errMsg(e));
    }
  }

  const totalSubMemories = useMemo(() => accounts.reduce((sum, a) => sum + (a.memories_used || 0), 0), [accounts]);
  const roleLabel = (r?: string) => r === 'admin' ? t('dash.sub.roleAdmin') : r === 'tester' ? t('dash.sub.roleTester') : r === 'viewer' ? t('dash.sub.roleViewer') : t('dash.sub.roleDeveloper');
  const roleDesc = (r: SubRole) => r === 'admin' ? t('dash.sub.roleAdminDesc') : r === 'tester' ? t('dash.sub.roleTesterDesc') : r === 'viewer' ? t('dash.sub.roleViewerDesc') : t('dash.sub.roleDeveloperDesc');

  if (loading) {
    return (
      <DashboardLayout>
        <DashboardLoading />
      </DashboardLayout>
    );
  }

  if (isSubAccount) {
    return (
      <DashboardLayout>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '60vh' }}>
          <div style={{ textAlign: 'center', maxWidth: 400 }}>
            <div style={{ width: 56, height: 56, borderRadius: 16, background: 'rgba(var(--accent-purple-rgb), 0.1)', display: 'flex', alignItems: 'center', justifyContent: 'center', margin: '0 auto 16px' }}>
              <Lock size={28} style={{ color: 'var(--accent-purple)' }} />
            </div>
            <h2 style={{ color: 'var(--text-primary)', fontSize: 18, fontWeight: 600, marginBottom: 8 }}>{t('dash.sub.managementUnavailable')}</h2>
            <p style={{ color: 'var(--text-secondary)', fontSize: 14, lineHeight: 1.6 }}>
              {t('dash.sub.subAccountNoManageDesc')}
            </p>
            <p style={{ color: 'var(--text-tertiary)', fontSize: 12, marginTop: 12 }}>
              {t('dash.sub.parentAccount')}{myStats?.parent_user || '-'}
            </p>
          </div>
        </div>
      </DashboardLayout>
    );
  }

  return (
    <DashboardLayout>
      <div style={{ marginBottom: 24 }}>
        <p style={{ fontFamily: 'var(--font-mono)', fontSize: 11, color: 'var(--accent-cyan)', letterSpacing: '0.16em', marginBottom: 10 }}>ACCOUNTS</p>
        <h1 style={{
          color: 'var(--text-primary)', fontSize: 'clamp(26px, 3.5vw, 36px)', fontWeight: 700,
          fontFamily: 'var(--font-display)', letterSpacing: '-0.025em', lineHeight: 1.1, marginBottom: 4,
        }}>{t('dash.sub.title')}</h1>
        <p style={{ color: 'var(--text-secondary)', fontSize: 14 }}>{t('dash.sub.subtitle')}</p>
      </div>

      {loadError && <ErrorBanner message={loadError} onRetry={retryLoad} />}
      {error && <ErrorBanner message={error} onClose={() => setError('')} />}

      {notice && (
        <div style={{ background: 'rgba(var(--accent-cyan-rgb), 0.08)', color: 'var(--accent-cyan)', border: '1px solid rgba(var(--accent-cyan-rgb), 0.2)', borderRadius: 10, padding: 12, marginBottom: 16, fontSize: 13, display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          {notice}
          <button onClick={() => setNotice('')} style={{ color: 'var(--accent-cyan)', background: 'none', border: 'none', cursor: 'pointer' }}><X size={14} /></button>
        </div>
      )}

      {/* 主账户 Banner */}
      <div style={{ borderLeft: '2px solid var(--accent-purple)', paddingLeft: 16, marginBottom: 20, display: 'flex', gap: 12, alignItems: 'center' }}>
        <Crown size={18} style={{ color: 'var(--accent-purple)', flexShrink: 0 }} />
        <div style={{ flex: 1 }}>
          <div style={{ color: 'var(--text-primary)', fontSize: 14, fontWeight: 600, marginBottom: 2 }}>{t('dash.sub.mainAccountLabel')} {myStats?.user_id || '-'}</div>
          <div style={{ color: 'var(--text-secondary)', fontSize: 12 }}>
            {t('dash.sub.mainAccountOwnership')}
            <span style={{ color: 'var(--accent-purple)', marginLeft: 6 }}>{t('dash.sub.planLabel')} {myStats?.plan || '-'} · {myStats?.memories_used || 0}/{myStats?.max_memories?.toLocaleString() || '-'} memories</span>
          </div>
        </div>
      </div>

      {/* Resource readouts — 一行仪器读数 */}
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: '14px 36px', padding: '14px 0', borderTop: '1px solid var(--border-light)', borderBottom: '1px solid var(--border-light)', marginBottom: 20 }}>
        <div>
          <p style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: 'var(--text-tertiary)', letterSpacing: '0.14em' }}>SUB ACCOUNTS</p>
          <p style={{ fontFamily: 'var(--font-display)', fontSize: 26, fontWeight: 600, color: 'var(--text-primary)', fontVariantNumeric: 'tabular-nums' }}>{accounts.length}</p>
        </div>
        <div>
          <p style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: 'var(--text-tertiary)', letterSpacing: '0.14em' }}>SUB MEMORIES</p>
          <p style={{ fontFamily: 'var(--font-display)', fontSize: 26, fontWeight: 600, color: 'var(--text-primary)', fontVariantNumeric: 'tabular-nums' }}>{totalSubMemories}</p>
        </div>
        <div>
          <p style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: 'var(--text-tertiary)', letterSpacing: '0.14em' }}>TOTAL USAGE</p>
          <p style={{ fontFamily: 'var(--font-display)', fontSize: 26, fontWeight: 600, color: 'var(--text-primary)', fontVariantNumeric: 'tabular-nums' }}>{(myStats?.memories_used || 0) + totalSubMemories}</p>
          <p style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: 'var(--text-tertiary)' }}>/ {myStats?.max_memories?.toLocaleString() || '-'}</p>
        </div>
        <div>
          <p style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: 'var(--text-tertiary)', letterSpacing: '0.14em' }}>ROLE</p>
          <p style={{ fontSize: 15, fontWeight: 600, color: 'var(--text-primary)', marginTop: 4 }}>{t('dash.sub.roleOwner')}</p>
          <p style={{ fontSize: 10.5, color: 'var(--text-tertiary)' }}>{t('dash.sub.roleOwnerDesc')}</p>
        </div>
      </div>

      {/* 权限矩阵 — 分级权限一览(真闸在后端) */}
      <div style={{ background: 'rgba(var(--overlay-rgb), 0.02)', border: '1px solid var(--border-light)', borderRadius: 14, padding: 16, marginBottom: 20, overflowX: 'auto' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
          <Shield size={14} style={{ color: 'var(--accent-cyan)' }} />
          <span style={{ color: 'var(--text-primary)', fontSize: 13, fontWeight: 600, fontFamily: 'var(--font-mono)' }}>{t('dash.sub.matrixTitle')}</span>
        </div>
        <table style={{ borderCollapse: 'collapse', width: '100%', fontSize: 11.5, minWidth: 560 }}>
          <thead>
            <tr>
              {['', t('dash.sub.matrixOwnerCol'), t('dash.sub.roleAdmin'), t('dash.sub.roleDeveloper'), t('dash.sub.roleTester'), t('dash.sub.roleViewer')].map((h, i) => (
                <th key={i} style={{ textAlign: i === 0 ? 'left' : 'center', padding: '6px 10px', color: 'var(--text-tertiary)', fontFamily: 'var(--font-mono)', fontSize: 10, letterSpacing: '0.06em', borderBottom: '1px solid var(--border-medium)' }}>{h}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {([
              ['dash.sub.matrixPermRead', 0], ['dash.sub.matrixPermWrite', 1], ['dash.sub.matrixPermDelete', 2],
              ['dash.sub.matrixPermSubaccount', 3], ['dash.sub.matrixPermApikey', 4], ['dash.sub.matrixPermTheme', 5],
              ['dash.sub.matrixPermOutput', 6], ['dash.sub.matrixPermEdit', 7],
            ] as const).map(([key, idx]) => (
              <tr key={key}>
                <td style={{ padding: '5px 10px', color: 'var(--text-secondary)', borderBottom: '1px solid var(--border-light)' }}>{t(key)}</td>
                {(['owner', 'admin', 'developer', 'tester', 'viewer'] as const).map(r => (
                  <td key={r} style={{ textAlign: 'center', padding: '5px 10px', borderBottom: '1px solid var(--border-light)' }}>
                    {ROLE_MATRIX[r][idx]
                      ? <Check size={12} style={{ color: 'var(--accent-cyan)', display: 'inline-block' }} />
                      : <Minus size={12} style={{ color: 'var(--text-tertiary)', opacity: 0.5, display: 'inline-block' }} />}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {/* 创建 */}
      <button onClick={() => setShowCreate(!showCreate)} style={{ background: 'transparent', color: 'var(--accent-purple)', border: '1px solid rgba(var(--accent-purple-rgb), 0.4)', padding: '8px 16px', borderRadius: 8, cursor: 'pointer', fontSize: 13, fontFamily: 'var(--font-mono)', marginBottom: 16 }}>
        <Plus size={15} style={{ verticalAlign: -3, marginRight: 4 }} /> {t('dash.sub.createAction')}
      </button>

      {showCreate && (
        <div style={{ background: 'rgba(var(--overlay-rgb), 0.03)', border: '1px solid rgba(var(--overlay-rgb), 0.06)', borderRadius: 14, padding: 16, marginBottom: 16 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
            <span style={{ color: 'var(--text-primary)', fontSize: 13, fontWeight: 600 }}>{t('dash.sub.createTitle')}</span>
            <span style={{ color: 'var(--text-tertiary)', fontSize: 11 }}>{t('dash.sub.belongTo')} {myStats?.user_id}</span>
          </div>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <input type="text" value={newId} onChange={e => setNewId(e.target.value)} placeholder={t('dash.sub.placeholderUserId')}
              style={{ background: 'rgba(0,0,0,0.3)', color: 'var(--text-primary)', border: '1px solid rgba(var(--overlay-rgb), 0.1)', borderRadius: 8, padding: '8px 12px', fontSize: 13, flex: '1 1 160px' }} />
            <input type="password" value={newPwd} onChange={e => setNewPwd(e.target.value)} placeholder={t('dash.sub.placeholderPassword')}
              style={{ background: 'rgba(0,0,0,0.3)', color: 'var(--text-primary)', border: '1px solid rgba(var(--overlay-rgb), 0.1)', borderRadius: 8, padding: '8px 12px', fontSize: 13, flex: '1 1 160px' }} />
            <button onClick={handleCreate} disabled={creating} style={{ background: 'var(--accent-purple)', color: '#fff', border: 'none', padding: '8px 20px', borderRadius: 8, cursor: 'pointer', opacity: creating ? 0.7 : 1 }}>
              {creating ? t('dash.sub.creating') : t('dash.sub.create')}
            </button>
          </div>
          {/* 分级角色选择 */}
          <div style={{ marginTop: 12 }}>
            <p style={{ fontFamily: 'var(--font-mono)', fontSize: 10, color: 'var(--text-tertiary)', letterSpacing: '0.14em', marginBottom: 8 }}>{t('dash.sub.roleSelectLabel').toUpperCase()}</p>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(190px, 1fr))', gap: 8 }}>
              {SUB_ROLES.map(r => (
                <button key={r} onClick={() => setNewRole(r)} style={{
                  textAlign: 'left', background: newRole === r ? 'rgba(var(--accent-purple-rgb), 0.12)' : 'rgba(0,0,0,0.2)',
                  border: `1px solid ${newRole === r ? ROLE_COLORS[r] : 'rgba(var(--overlay-rgb), 0.08)'}`,
                  borderRadius: 10, padding: '9px 12px', cursor: 'pointer',
                }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 3 }}>
                    <span style={{ width: 7, height: 7, borderRadius: '50%', background: ROLE_COLORS[r], display: 'inline-block' }} />
                    <span style={{ color: 'var(--text-primary)', fontSize: 12.5, fontWeight: 600 }}>{roleLabel(r)}</span>
                  </div>
                  <div style={{ color: 'var(--text-tertiary)', fontSize: 10.5, lineHeight: 1.5 }}>{roleDesc(r)}</div>
                </button>
              ))}
            </div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 10, color: 'var(--accent-purple)', fontSize: 11 }}>
            <AlertTriangle size={12} /> {t('dash.sub.inheritNotice')}
          </div>
        </div>
      )}

      {/* Account List */}
      {accounts.length === 0 && loadError ? null : accounts.length === 0 ? (
        <div style={{ textAlign: 'center', padding: 48, color: 'var(--text-tertiary)', fontSize: 14 }}>
          <Users size={32} style={{ color: 'var(--text-tertiary)', display: 'block', margin: '0 auto 12px' }} />
          {t('dash.sub.emptyHint')}
        </div>
      ) : (
        <div>
          {/* Header */}
          <div style={{ display: 'grid', gridTemplateColumns: '2fr 100px 110px 160px 100px 60px', padding: '10px 4px', fontSize: 10, color: 'var(--text-tertiary)', textTransform: 'uppercase', letterSpacing: '0.06em', fontFamily: 'var(--font-mono)', borderBottom: '1px solid var(--border-medium)' }}>
            <span>{t('dash.sub.colUser')}</span><span>{t('dash.sub.colPlan')}</span><span>{t('dash.sub.colMemories')}</span><span>{t('dash.sub.colRole')}</span><span>{t('dash.sub.colCreatedAt')}</span><span></span>
          </div>
          {/* Rows */}
          {accounts.map(acc => (
            <div key={acc.user_id} style={{ display: 'grid', gridTemplateColumns: '2fr 100px 110px 160px 100px 60px', padding: '13px 4px', borderBottom: '1px solid var(--border-light)', alignItems: 'center' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <div style={{ width: 28, height: 28, borderRadius: 8, background: 'rgba(var(--accent-purple-rgb), 0.1)', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                  <UserCheck size={14} style={{ color: 'var(--accent-purple)' }} />
                </div>
                <div>
                  <div style={{ color: 'var(--text-primary)', fontSize: 13, fontFamily: 'var(--font-mono)' }}>{acc.user_id}</div>
                  <div style={{ color: 'var(--text-tertiary)', fontSize: 10 }}>{t('dash.sub.rowSubAccountLabel')}</div>
                </div>
              </div>
              <span style={{ color: 'var(--text-secondary)', fontSize: 12 }}>{acc.plan || 'Free'}</span>
              <div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                  <Brain size={10} style={{ color: acc.memories_used ? 'var(--accent-cyan)' : 'var(--text-tertiary)' }} />
                  <span style={{ color: acc.memories_used ? 'var(--text-primary)' : 'var(--text-tertiary)', fontSize: 12 }}>{acc.memories_used || 0}</span>
                </div>
                {acc.memories_used > 0 && (
                  <div style={{ width: '100%', height: 3, background: 'rgba(var(--overlay-rgb), 0.04)', borderRadius: 2, marginTop: 4 }}>
                    <div style={{ width: `${Math.min((acc.memories_used / (myStats?.max_memories || 1)) * 100, 100)}%`, height: '100%', background: 'var(--accent-cyan)', borderRadius: 2 }} />
                  </div>
                )}
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <span style={{
                  display: 'inline-flex', alignItems: 'center', gap: 5, padding: '3px 9px', borderRadius: 20,
                  background: `${ROLE_COLORS[acc.role || 'developer']}1a`, border: `1px solid ${ROLE_COLORS[acc.role || 'developer']}55`,
                  color: ROLE_COLORS[acc.role || 'developer'], fontSize: 11, fontFamily: 'var(--font-mono)', fontWeight: 600,
                }}>
                  <span style={{ width: 6, height: 6, borderRadius: '50%', background: ROLE_COLORS[acc.role || 'developer'] }} />
                  {roleLabel(acc.role)}
                </span>
                <select
                  value={acc.role || 'developer'}
                  onChange={e => handleRoleChange(acc.user_id, e.target.value as SubRole)}
                  aria-label={`role-${acc.user_id}`}
                  style={{ background: 'rgba(0,0,0,0.3)', color: 'var(--text-secondary)', border: '1px solid rgba(var(--overlay-rgb), 0.1)', borderRadius: 6, padding: '3px 6px', fontSize: 11, cursor: 'pointer' }}
                >
                  {SUB_ROLES.map(r => <option key={r} value={r}>{r}</option>)}
                </select>
              </div>
              <div style={{ gridColumn: '1 / -1', display: 'flex', flexWrap: 'wrap', gap: 8, paddingTop: 4 }}>
                {PERMISSIONS.map(perm => {
                  const selected = (acc.custom_permissions ?? acc.effective_permissions ?? []).includes(perm);
                  return (
                    <label key={perm} style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 10.5, color: 'var(--text-secondary)' }}>
                      <input
                        type="checkbox"
                        checked={selected}
                        onChange={async (e) => {
                          const current = new Set(acc.custom_permissions ?? acc.effective_permissions ?? []);
                          if (e.target.checked) current.add(perm); else current.delete(perm);
                          const permissions = [...current];
                          await setSubAccountPermissions(acc.user_id, permissions);
                          setAccounts(prev => prev.map(a => a.user_id === acc.user_id ? { ...a, custom_permissions: permissions, effective_permissions: permissions } : a));
                        }}
                      />
                      {perm}
                    </label>
                  );
                })}
                <button type="button" onClick={async () => {
                  await setSubAccountPermissions(acc.user_id, null);
                  setAccounts(prev => prev.map(a => a.user_id === acc.user_id ? { ...a, custom_permissions: null } : a));
                }} style={{ fontSize: 10.5, color: 'var(--text-tertiary)', background: 'none', border: 'none', cursor: 'pointer' }}>
                  恢复角色默认
                </button>
              </div>
              <span style={{ color: 'var(--text-tertiary)', fontSize: 11 }}>{new Date(acc.created_at * 1000).toLocaleDateString()}</span>
              <div style={{ textAlign: 'right' }}>
                <button onClick={() => handleRevoke(acc.user_id)}
                  style={{ color: 'var(--danger-red)', background: 'none', border: 'none', cursor: 'pointer', padding: 6, borderRadius: 6 }}
                  onMouseEnter={e => e.currentTarget.style.background = 'rgba(248,113,113,0.08)'}
                  onMouseLeave={e => e.currentTarget.style.background = 'transparent'}>
                  <Trash2 size={14} />
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

    </DashboardLayout>
  );
}
