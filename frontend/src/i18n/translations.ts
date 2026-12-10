export type Language = 'zh' | 'en';

// ── Phase 1 Translation Keys ──
export type TranslationKey =
  // Common
  | 'common.retry' | 'common.close' | 'common.backHome'
  | 'common.closeMenu' | 'common.openMenu' | 'common.showPassword' | 'common.hidePassword' | 'common.or'
  // Navigation
  | 'nav.home' | 'nav.quickStart' | 'nav.docs' | 'nav.benchmarks'
  | 'nav.console' | 'nav.getStarted' | 'nav.overview' | 'nav.memories' | 'nav.graph'
  | 'nav.subAccounts' | 'nav.logout' | 'nav.ariaHome'
  // Footer
  | 'footer.brand' | 'footer.tagline' | 'footer.docs' | 'footer.quickStart' | 'footer.apiDocs'
  | 'footer.mcpProtocol' | 'footer.benchmarks' | 'footer.community'
  | 'footer.copyright' | 'footer.contact'
  // Home - Hero
  | 'home.hero.title' | 'home.hero.taglineZh' | 'home.hero.taglineEn'
  | 'home.hero.ctaPrimary' | 'home.hero.ctaSecondary' | 'home.hero.ctaTertiary'
  | 'home.hero.crossDevice' | 'home.crossDevice.title' | 'home.crossDevice.desc'
  | 'home.hero.stat1Label' | 'home.hero.stat2Label' | 'home.hero.stat3Label'
  // Home - Marquee
  | 'home.marquee.1' | 'home.marquee.2' | 'home.marquee.3' | 'home.marquee.4'
  | 'home.marquee.5' | 'home.marquee.6' | 'home.marquee.7'
  // Home - Features
  | 'home.features.title' | 'home.features.subtitle'
  | 'home.feature1.title' | 'home.feature1.desc' | 'home.feature1.link'
  | 'home.feature2.title' | 'home.feature2.desc' | 'home.feature2.link'
  | 'home.feature3.title' | 'home.feature3.desc' | 'home.feature3.link'
  | 'home.feature4.title' | 'home.feature4.desc' | 'home.feature4.link'
  // Home - QuickStart
  | 'home.quickStart.title' | 'home.quickStart.desc'
  | 'home.quickStart.feat1' | 'home.quickStart.feat2' | 'home.quickStart.feat3'
  // Home - Capabilities
  | 'home.cap.title' | 'home.cap.subtitle'
  | 'home.cap1.name' | 'home.cap1.desc'
  | 'home.cap2.name' | 'home.cap2.desc'
  | 'home.cap3.name' | 'home.cap3.desc'
  | 'home.cap4.name' | 'home.cap4.desc'
  | 'home.cap5.name' | 'home.cap5.desc'
  | 'home.cap6.name' | 'home.cap6.desc'
  // Home - CTA
  | 'home.cta.title' | 'home.cta.subtitle' | 'home.cta.button' | 'home.cta.note'
  // Home - CrossDevice steps
  | 'home.crossDevice.step1Title' | 'home.crossDevice.step1Desc'
  | 'home.crossDevice.step2Title' | 'home.crossDevice.step2Desc'
  | 'home.crossDevice.step3Title' | 'home.crossDevice.step3Desc'
  | 'home.crossDevice.step4Title' | 'home.crossDevice.step4Desc'
  | 'home.crossDevice.caption'
  // Login
  | 'login.title' | 'login.subtitle' | 'login.username' | 'login.password'
  | 'login.submit' | 'login.registerLink' | 'login.error'
  // Register
  | 'register.title' | 'register.subtitle' | 'register.username'
  | 'register.password' | 'register.confirmPassword' | 'register.inviteCode'
  | 'register.submit' | 'register.loginLink' | 'register.passwordMismatch'
  | 'register.passwordWeak' | 'register.passwordFair' | 'register.passwordGood'
  | 'register.passwordStrong'
  | 'register.errorFillFields' | 'register.errorFailed' | 'register.errorInviteCode'
  | 'register.errorPasswordShort'
  // Dashboard
  | 'dash.loadingSync'
  // Dashboard - Sub Accounts
  | 'dash.sub.title' | 'dash.sub.subtitle' | 'dash.sub.managementUnavailable'
  | 'dash.sub.subAccountNoManageDesc' | 'dash.sub.parentAccount' | 'dash.sub.mainAccountLabel'
  | 'dash.sub.mainAccountOwnership' | 'dash.sub.planLabel'
  | 'dash.sub.roleOwner' | 'dash.sub.roleOwnerDesc'
  | 'dash.sub.createAction' | 'dash.sub.createTitle' | 'dash.sub.belongTo'
  | 'dash.sub.placeholderUserId' | 'dash.sub.placeholderPassword'
  | 'dash.sub.creating' | 'dash.sub.create' | 'dash.sub.inheritNotice'
  | 'dash.sub.emptyHint' | 'dash.sub.colUser' | 'dash.sub.colPlan'
  | 'dash.sub.colMemories' | 'dash.sub.colCreatedAt'
  | 'dash.sub.rowSubAccountLabel'
  | 'dash.sub.revokeConfirmPrefix' | 'dash.sub.revokeConfirmSuffix'
  // Dashboard - Sub Accounts RBAC
  | 'dash.sub.colRole' | 'dash.sub.roleAdmin' | 'dash.sub.roleDeveloper' | 'dash.sub.roleTester' | 'dash.sub.roleViewer'
  | 'dash.sub.roleAdminDesc' | 'dash.sub.roleDeveloperDesc' | 'dash.sub.roleTesterDesc' | 'dash.sub.roleViewerDesc'
  | 'dash.sub.roleSelectLabel' | 'dash.sub.changeRoleConfirm' | 'dash.sub.roleChanged'
  | 'dash.sub.matrixTitle' | 'dash.sub.matrixPermRead' | 'dash.sub.matrixPermWrite' | 'dash.sub.matrixPermDelete'
  | 'dash.sub.matrixPermSubaccount' | 'dash.sub.matrixPermApikey' | 'dash.sub.matrixPermTheme'
  | 'dash.sub.matrixPermOutput' | 'dash.sub.matrixPermEdit' | 'dash.sub.matrixOwnerCol'
  // Dashboard - Overview
  | 'dash.overview.welcome' | 'dash.overview.welcome_comma'
  | 'dash.overview.retry' | 'dash.overview.memories'
  | 'dash.overview.cap'
  | 'dash.overview.main_account' | 'dash.overview.sub_account'
  | 'dash.overview.enabled' | 'dash.overview.not_configured'
  | 'dash.overview.online' | 'dash.overview.refresh_invite'
  | 'dash.overview.memory_trend' | 'dash.overview.api_trend'
  | 'dash.overview.total' | 'dash.overview.times' | 'dash.overview.label_distribution'
  | 'dash.overview.memory_age' | 'dash.overview.cluster_overview_prefix'
  | 'dash.overview.cluster_overview_suffix' | 'dash.overview.cluster' | 'dash.overview.nodes'
  | 'dash.overview.recent_memories' | 'dash.overview.view_all' | 'dash.overview.no_memories'
  // Dashboard - Graph
  | 'dash.graph.title' | 'dash.graph.stats.nodes' | 'dash.graph.stats.edges'
  | 'dash.graph.stats.clusters' | 'dash.graph.filter.placeholder' | 'dash.graph.retry'
  | 'dash.graph.stats.highways' | 'dash.graph.lod.label'
  | 'dash.graph.node.title' | 'dash.graph.node.relations' | 'dash.graph.node.mass'
  | 'dash.graph.node.labels' | 'dash.graph.node.content' | 'dash.graph.concepts'
  | 'dash.graph.clusters' | 'dash.graph.edge.similar' | 'dash.graph.edge.related'
  | 'dash.graph.edge.contradicts' | 'dash.graph.edge.precedes' | 'dash.graph.edge.contains'
  | 'dash.graph.mode.overview' | 'dash.graph.mode.observe' | 'dash.graph.mode.hint'
  | 'dash.graph.kpi.expanded' | 'dash.graph.kpi.collapseAll'
  | 'dash.graph.super.ungrouped' | 'dash.graph.super.clickToExpand' | 'dash.graph.super.clickToCollapse'
  // Dashboard - Memories
  | 'dash.mem.title' | 'dash.mem.tabAll' | 'dash.mem.tabMemories' | 'dash.mem.tabDocs'
  | 'dash.mem.searchResultSuffix' | 'dash.mem.docSuffix' | 'dash.mem.memorySuffix'
  | 'dash.mem.contentSuffix' | 'dash.mem.totalPrefix' | 'dash.mem.storeMemory'
  | 'dash.mem.storePlaceholder' | 'dash.mem.storing'
  | 'dash.mem.searchPlaceholder' | 'dash.mem.filter' | 'dash.mem.search'
  | 'dash.mem.timeRange' | 'dash.mem.rangeAll' | 'dash.mem.rangeToday' | 'dash.mem.rangeWeek'
  | 'dash.mem.rangeMonth' | 'dash.mem.sortBy' | 'dash.mem.sortNewest' | 'dash.mem.sortOldest'
  | 'dash.mem.labels' | 'dash.mem.labelsSelected' | 'dash.mem.score' | 'dash.mem.tierPrimary'
  | 'dash.mem.tierHub' | 'dash.mem.tierExperiential' | 'dash.mem.tierContext'
  | 'dash.mem.saving' | 'dash.mem.save' | 'dash.mem.cancel' | 'dash.mem.copied'
  | 'dash.mem.edit' | 'dash.mem.delete' | 'dash.mem.deleteConfirm' | 'dash.mem.deleteFailed'
  | 'dash.mem.forget' | 'dash.mem.forgetFailed' | 'dash.mem.forgetHint' | 'dash.mem.deleteHint'
  | 'dash.mem.storeDeduped' | 'dash.mem.storeExists' | 'dash.mem.storeOk' | 'dash.mem.storeFailed'
  | 'dash.mem.emptySearchPrefix' | 'dash.mem.emptySearchSuffix'
  | 'dash.mem.emptySearchHint' | 'dash.mem.emptyFilter' | 'dash.mem.emptyTitle' | 'dash.mem.emptyHint'
  | 'dash.mem.pageLabel' | 'dash.mem.pageUnit' | 'dash.mem.prevPage' | 'dash.mem.nextPage'
  // Guide
  | 'guide.title' | 'guide.subtitle'
  | 'guide.step1.title' | 'guide.step1.desc'
  | 'guide.step2.title' | 'guide.step2.desc'
  | 'guide.step3.title' | 'guide.step3.desc'
  | 'guide.step4.title' | 'guide.step4.desc'
  | 'guide.step5.title' | 'guide.step5.desc'
  | 'guide.terminalTitle' | 'guide.mcpTitle' | 'guide.mcpDesc'
  | 'guide.viewApiDocs' | 'guide.copy' | 'guide.copied'
  // Docs page
  | 'docs.title' | 'docs.introPrefix' | 'docs.introSuffix'
  | 'docs.copied' | 'docs.copyFullUrl' | 'docs.viewGuide'
  // Docs page - API_SECTIONS (section titles/descs + endpoint descs)
  | 'docs.section.auth.title' | 'docs.section.auth.desc'
  | 'docs.section.auth.ep1.desc' | 'docs.section.auth.ep2.desc' | 'docs.section.auth.ep3.desc'
  | 'docs.section.memory.title' | 'docs.section.memory.desc'
  | 'docs.section.memory.ep1.desc' | 'docs.section.memory.ep2.desc' | 'docs.section.memory.ep3.desc'
  | 'docs.section.memory.ep6.desc'
  | 'docs.section.memory.ep7.desc' | 'docs.section.memory.ep8.desc' | 'docs.section.memory.epForget.desc'
  | 'docs.section.stats.title' | 'docs.section.stats.desc'
  | 'docs.section.stats.ep1.desc' | 'docs.section.stats.ep2.desc' | 'docs.section.stats.ep3.desc'
  | 'docs.section.stats.ep4.desc'
  | 'docs.section.protocol.title' | 'docs.section.protocol.desc'
  | 'docs.section.protocol.ep1.desc'
  | 'docs.section.identity.title' | 'docs.section.identity.desc'
  | 'docs.section.identity.ep1.desc' | 'docs.section.identity.ep2.desc' | 'docs.section.identity.ep3.desc'
  | 'docs.section.subaccount.title' | 'docs.section.subaccount.desc'
  | 'docs.section.subaccount.ep1.desc' | 'docs.section.subaccount.ep2.desc' | 'docs.section.subaccount.ep3.desc'
  | 'docs.section.mcp.title' | 'docs.section.mcp.desc'
  | 'docs.section.mcp.ep1.desc' | 'docs.section.mcp.ep2.desc'
  // SMRP Protocol page
  | 'smrp.title' | 'smrp.subtitle'
  | 'smrp.heroLeadPrefix' | 'smrp.heroTier' | 'smrp.heroLeadMid1' | 'smrp.heroSource'
  | 'smrp.heroLeadMid2' | 'smrp.heroTopology' | 'smrp.heroLeadSuffix'
  | 'smrp.meta.version' | 'smrp.meta.specBy' | 'smrp.meta.category' | 'smrp.meta.orthogonal'
  | 'smrp.whyTitle'
  | 'smrp.consequence.primary.title' | 'smrp.consequence.primary.desc'
  | 'smrp.consequence.emergence.title' | 'smrp.consequence.emergence.desc'
  | 'smrp.consequence.score.title' | 'smrp.consequence.score.desc'
  | 'smrp.envelope' | 'smrp.envelopeLeadPrefix' | 'smrp.envelopeProtocol'
  | 'smrp.envelopeData' | 'smrp.envelopeStatus'
  | 'smrp.tierTitle'
  | 'smrp.tier.primary.def' | 'smrp.tier.primary.use'
  | 'smrp.tier.contextual.def' | 'smrp.tier.contextual.use'
  | 'smrp.tier.experiential.def' | 'smrp.tier.experiential.use'
  | 'smrp.tier.hub.def' | 'smrp.tier.hub.use'
  | 'smrp.placementTitle'
  | 'smrp.betterTitle'
  | 'smrp.benefit.consumer.who' | 'smrp.benefit.consumer.point'
  | 'smrp.benefit.implementer.who' | 'smrp.benefit.implementer.point'
  | 'smrp.benefit.industry.who' | 'smrp.benefit.industry.point'
  | 'smrp.engReasonTitle'
  | 'smrp.principlesTitle'
  | 'smrp.principle.p1.title' | 'smrp.principle.p1.desc'
  | 'smrp.principle.p2.title' | 'smrp.principle.p2.desc'
  | 'smrp.principle.p3.title' | 'smrp.principle.p3.desc'
  | 'smrp.principle.p6.title' | 'smrp.principle.p6.desc'
  | 'smrp.ctaTitle' | 'smrp.ctaButton' | 'smrp.ctaApiRef' | 'smrp.ctaPublic'
  // SMRP Protocol page - body paragraphs (inline-bold splits)
  | 'smrp.body.whyLeadPre' | 'smrp.body.whyLeadBold' | 'smrp.body.whyLeadMid' | 'smrp.body.whyLeadPost'
  | 'smrp.body.gapPre' | 'smrp.body.gapBold' | 'smrp.body.gapPost'
  | 'smrp.body.tierMustPre' | 'smrp.body.tierMustBold' | 'smrp.body.tierMustPost'
  | 'smrp.body.placementPre' | 'smrp.body.placementBold1' | 'smrp.body.placementMid'
  | 'smrp.body.placementBold2' | 'smrp.body.placementPost'
  | 'smrp.body.engReasonPre' | 'smrp.body.engReasonBold' | 'smrp.body.engReasonPost'
  | 'smrp.body.ctaPre' | 'smrp.body.ctaMid' | 'smrp.body.ctaPost'
  | 'smrp.body.sourceIndependent'
  // Benchmarks page
  | 'bench.title' | 'bench.intro'
  | 'bench.spec.server' | 'bench.spec.embedModel' | 'bench.spec.embedModelValue'
  | 'bench.spec.storage' | 'bench.spec.storageValue' | 'bench.spec.runtime'
  | 'bench.metric.globalMemories' | 'bench.metric.activeUsers'
  | 'bench.metric.mcpTools' | 'bench.live.title' | 'bench.live.desc' | 'bench.live.measuring' | 'bench.live.failed' | 'bench.base.badge'
  | 'bench.metric.unitRecords' | 'bench.metric.unitItems' | 'bench.metric.unitPeople'
  | 'bench.latency.title' | 'bench.latency.subtitle'
  | 'bench.throughput.title' | 'bench.throughput.subtitle'
  | 'bench.throughput.labelFormatter' | 'bench.throughput.legendLatency'
  | 'bench.graph.title' | 'bench.graph.subtitle' | 'bench.graph.labelFormatter'
  | 'bench.graph.legendBuild' | 'bench.graph.legendSearch' | 'bench.graph.legendRecall'
  | 'bench.embedBatch.title' | 'bench.embedBatch.subtitle'
  | 'bench.embedBatch.legendThroughput' | 'bench.embedBatch.legendLatency'
  | 'bench.smrp.title' | 'bench.smrp.badge' | 'bench.smrp.desc'
  | 'bench.smrp.latencyTitle' | 'bench.smrp.recallNote' | 'bench.smrp.structTitle'
  | 'bench.smrp.struct.space_stats' | 'bench.smrp.struct.memory_search'
  | 'bench.smrp.struct.memory_recall' | 'bench.smrp.struct.memory_get'
  | 'bench.smrp.struct.knowledge_relations' | 'bench.smrp.struct.memory_create'
  | 'bench.smrp.createTitle' | 'bench.smrp.conclusion'
  | 'bench.beir.title' | 'bench.beir.desc' | 'bench.beir.ndcgTitle'
  | 'bench.beir.fullMetrics'
  | 'bench.beir.metric.ndcg' | 'bench.beir.metric.mrr'
  | 'bench.beir.metric.recall' | 'bench.beir.metric.precision'
  | 'bench.beir.metric.avgLatencyLabel' | 'bench.beir.metric.avgLatency'
  | 'bench.beir.method'
  | 'bench.kpi.title' | 'bench.kpi.createDesc' | 'bench.kpi.searchDesc'
  | 'bench.kpi.feedbackDesc' | 'bench.kpi.env'
  ;

export const translations: Record<Language, Record<TranslationKey, string>> = {
  zh: {
    // Common
    'common.retry': '重试',
    'common.close': '关闭',
    'common.backHome': '返回首页',
    'common.closeMenu': '关闭菜单',
    'common.openMenu': '打开菜单',
    'common.showPassword': '显示密码',
    'common.hidePassword': '隐藏密码',
    'common.or': '或',
    // Navigation
    'nav.home': '首页',
    'nav.quickStart': '快速上手',
    'nav.docs': '文档',
    'nav.benchmarks': '基准测试',
    'nav.console': '控制台',
    'nav.getStarted': '开始使用',
    'nav.overview': '总览',
    'nav.memories': '记忆',
    'nav.graph': '知识图谱',
    'nav.subAccounts': '子账户',
    'nav.logout': '退出登录',
    'nav.ariaHome': 'Epicode 首页',
    // Footer
    'footer.brand': 'Epicode — AI Memory Operating System',
    'footer.tagline': '给 AI 一个永不遗忘的记忆',
    'footer.docs': '文档',
    'footer.quickStart': '快速上手',
    'footer.apiDocs': 'API 文档',
    'footer.mcpProtocol': 'SMRP 协议',
    'footer.benchmarks': '性能基准',
    'footer.community': '链接',
    'footer.copyright': '© 2025 Epicode. 保留所有权利。',
    'footer.contact': '联系我们',
    // Home - Hero
    'home.hero.title': 'Epicode',
    'home.hero.taglineZh': '给 AI 一个永不遗忘的记忆',
    'home.hero.taglineEn': 'Give AI an unforgettable memory',
    'home.hero.ctaPrimary': '立即体验',
    'home.hero.ctaSecondary': '查看文档',
    'home.hero.ctaTertiary': '快速上手',
    'home.hero.crossDevice': '让你的 AI 拥有跨端的能力',
    'home.crossDevice.title': '让你的 AI 拥有跨端的能力',
    'home.crossDevice.desc': '一次记忆，处处可用。无论你在哪个设备、用哪个 AI 代理，Epicode 让经验如影随形。',
    'home.hero.stat1Label': '注册用户',
    'home.hero.stat2Label': '记忆存储量',
    'home.hero.stat3Label': 'MCP 操作',
    // Marquee
    'home.marquee.1': '向量记忆',
    'home.marquee.2': '语义搜索',
    'home.marquee.3': '知识图谱',
    'home.marquee.4': 'MCP 集成',
    'home.marquee.5': '跨端点',
    'home.marquee.6': '生命周期',
    'home.marquee.7': 'API Key 认证',
    // Features
    'home.features.title': '四大记忆支柱',
    'home.features.subtitle': 'Epicode 为 AI 长期记忆提供基础基础设施',
    'home.feature1.title': '向量记忆存储',
    'home.feature1.desc': '为 AI 记忆提供持久化向量存储。每一条信息都被嵌入、索引，并在跨会话中可检索。',
    'home.feature1.link': '了解更多',
    'home.feature2.title': '四维检索',
    'home.feature2.desc': '记忆存放在带 log₂ 时间轴的四维空间里，检索按时代邻近与几何邻近排序：查询先桥接到标签，再在顶点共享图上扩散。生产账号实测：时间锚定查询 nDCG 平均 +0.10（5/5 种子显著），真实查询由三位互不知情的 LLM 盲评给出 74 : 28。',
    'home.feature2.link': '了解更多',
    'home.feature3.title': '知识图谱',
    'home.feature3.desc': '自动关系提取创建互联记忆的动态图谱，实现深度回忆和上下文理解。',
    'home.feature3.link': '了解更多',
    'home.feature4.title': 'MCP 集成',
    'home.feature4.desc': '7 个 MCP 工具（30 个操作）提供对记忆操作的统一访问。标准化协议让任何 AI 代理都能存储、搜索和回忆。',
    'home.feature4.link': '了解更多',
    // QuickStart
    'home.quickStart.title': '几分钟内开始',
    'home.quickStart.desc': '只需几行代码即可将 Epicode 集成到您的 AI 代理中。',
    'home.quickStart.feat1': '异步支持，自动重试',
    'home.quickStart.feat2': '完整的 TypeScript 类型安全',
    'home.quickStart.feat3': '零配置即可使用',
    // Capabilities
    'home.cap.title': '六大内置能力',
    'home.cap.subtitle': '开箱即用的预配置能力',
    'home.cap1.name': '记忆智能存取',
    'home.cap1.desc': 'Smart Memory Access',
    'home.cap2.name': '自动维护循环',
    'home.cap2.desc': 'Auto Maintenance',
    'home.cap3.name': '知识图谱导航',
    'home.cap3.desc': 'Graph Navigation',
    'home.cap4.name': '上下文管理',
    'home.cap4.desc': 'Context Management',
    'home.cap5.name': '质量自控',
    'home.cap5.desc': 'Quality Control',
    'home.cap6.name': '系统全览',
    'home.cap6.desc': 'System Overview',
    // CTA
    'home.cta.title': '准备好赋予 AI 记忆了吗？',
    'home.cta.subtitle': '立即开始构建持久化的 AI 体验。',
    'home.cta.button': '免费开始使用',
    'home.cta.note': '无需信用卡。免费版包含 1,000 条记忆。',
    // CrossDevice steps
    'home.crossDevice.step1Title': '办公室 - Cursor',
    'home.crossDevice.step1Desc': '编码时自动积累经验：架构决策、Bug 修复、踩坑记录',
    'home.crossDevice.step2Title': 'Epicode 云端记忆',
    'home.crossDevice.step2Desc': 'MCP 协议统一接入，所有经验实时同步到空间记忆',
    'home.crossDevice.step3Title': '家里 - opencode',
    'home.crossDevice.step3Desc': '打开任意终端，ctx_load 一键恢复完整项目上下文',
    'home.crossDevice.step4Title': '移动端 - API 调用',
    'home.crossDevice.step4Desc': 'REST API 随时检索记忆，跨设备无缝衔接',
    'home.crossDevice.caption': 'ctx_load → 恢复项目上下文 → memory_search → 精准召回 → 继续工作',
    // Login
    'login.title': '登录',
    'login.subtitle': '输入凭证以访问控制台',
    'login.username': '用户名',
    'login.password': '密码',
    'login.submit': '登录',
    'login.registerLink': '还没有账号？注册',
    'login.error': '用户名或密码错误',
    // Register
    'register.title': '创建账号',
    'register.subtitle': '注册获取 Epicode API 访问权限',
    'register.username': '选择用户名',
    'register.password': '创建密码',
    'register.confirmPassword': '确认密码',
    'register.inviteCode': '邀请码（可选）',
    'register.submit': '创建账号',
    'register.loginLink': '已有账号？登录',
    'register.passwordMismatch': '两次输入的密码不一致',
    'register.passwordWeak': '弱',
    'register.passwordFair': '一般',
    'register.passwordGood': '良好',
    'register.passwordStrong': '强',
    'register.errorFillFields': '请填写所有必填项',
    'register.errorFailed': '注册失败，请稍后重试',
    'register.errorInviteCode': '邀请码无效或已过期',
    'register.errorPasswordShort': '密码至少需要 6 个字符',
    // Dashboard
    'dash.loadingSync': '同步记忆空间',
    // Dashboard - Sub Accounts
    'dash.sub.title': '子账户',
    'dash.sub.subtitle': '管理主账户下的团队访问权限',
    'dash.sub.managementUnavailable': '子账户管理不可用',
    'dash.sub.subAccountNoManageDesc': '子账户无法管理其他子账户。此功能仅对主账户开放。',
    'dash.sub.parentAccount': '归属主账户：',
    'dash.sub.mainAccountLabel': '主账户：',
    'dash.sub.mainAccountOwnership': '您拥有所有子账户的完整所有权。子账户无法创建自己的子账户或修改此账户。',
    'dash.sub.planLabel': '套餐：',
    'dash.sub.roleOwner': '所有者',
    'dash.sub.roleOwnerDesc': '完整管理权限',
    'dash.sub.createAction': '创建 子账户',
    'dash.sub.createTitle': '新建子账户',
    'dash.sub.belongTo': '归属：',
    'dash.sub.placeholderUserId': '用户 ID',
    'dash.sub.placeholderPassword': '密码',
    'dash.sub.creating': '创建中...',
    'dash.sub.create': '创建',
    'dash.sub.inheritNotice': '子账户继承您的套餐配额，且无法创建自己的子账户。',
    'dash.sub.emptyHint': '暂无子账户。为您的团队成员创建一个。',
    'dash.sub.colUser': '用户',
    'dash.sub.colPlan': '套餐',
    'dash.sub.colMemories': '记忆数',
    'dash.sub.colCreatedAt': '创建时间',
    'dash.sub.rowSubAccountLabel': '子账户',
    'dash.sub.revokeConfirmPrefix': '撤销子账户',
    'dash.sub.revokeConfirmSuffix': '? This will permanently delete all their memories.',
    // Dashboard - Sub Accounts RBAC
    'dash.sub.colRole': '角色',
    'dash.sub.roleAdmin': '管理员',
    'dash.sub.roleDeveloper': '开发者',
    'dash.sub.roleTester': '测试者',
    'dash.sub.roleViewer': '观察者',
    'dash.sub.roleAdminDesc': '全权代理运维 · 含子账户管理与角色分配',
    'dash.sub.roleDeveloperDesc': '全数据功能 · 记忆读写删/密钥/主题/输出控制',
    'dash.sub.roleTesterDesc': '可写可读 · 不可删除/管理',
    'dash.sub.roleViewerDesc': '只读 · 检索/图谱/统计',
    'dash.sub.roleSelectLabel': '分配角色',
    'dash.sub.changeRoleConfirm': '确认将 "{user}" 的角色改为 {role}？权限将立即生效。',
    'dash.sub.roleChanged': '角色已更新',
    'dash.sub.matrixTitle': '权限矩阵',
    'dash.sub.matrixPermRead': '记忆读取',
    'dash.sub.matrixPermWrite': '记忆写入',
    'dash.sub.matrixPermDelete': '记忆删除',
    'dash.sub.matrixPermSubaccount': '子账户管理',
    'dash.sub.matrixPermApikey': '密钥管理',
    'dash.sub.matrixPermTheme': '主题自定义',
    'dash.sub.matrixPermOutput': '记忆输出控制',
    'dash.sub.matrixPermEdit': '权限配置编辑',
    'dash.sub.matrixOwnerCol': '主账户',
    // Dashboard - Overview
    'dash.overview.welcome': '欢迎回来',
    'dash.overview.welcome_comma': '，',
    'dash.overview.retry': '重试',
    'dash.overview.memories': '记忆数',
    'dash.overview.cap': '上限',
    'dash.overview.main_account': '主账户',
    'dash.overview.sub_account': '子账户',
    'dash.overview.enabled': '已启用',
    'dash.overview.not_configured': '未配置',
    'dash.overview.online': '在线',
    'dash.overview.refresh_invite': '刷新邀请码',
    'dash.overview.memory_trend': '记忆增长趋势（30天）',
    'dash.overview.api_trend': 'API 调用趋势（30天）',
    'dash.overview.total': '累计',
    'dash.overview.times': '次',
    'dash.overview.label_distribution': '标签分布',
    'dash.overview.memory_age': '记忆时间分布',
    'dash.overview.cluster_overview_prefix': '聚类概览（',
    'dash.overview.cluster_overview_suffix': '  个聚类）',
    'dash.overview.cluster': '聚类',
    'dash.overview.nodes': '个节点',
    'dash.overview.recent_memories': '最近记忆',
    'dash.overview.view_all': '查看全部',
    'dash.overview.no_memories': '暂无记忆',
    // Dashboard - Graph
    'dash.graph.title': '知识图谱',
    'dash.graph.stats.nodes': '节点',
    'dash.graph.stats.edges': '关系',
    'dash.graph.stats.clusters': '聚类',
    'dash.graph.stats.highways': '主干道',
    'dash.graph.lod.label': '边强度下限: 低于此值的边不渲染(大规模图LOD)',
    'dash.graph.filter.placeholder': '过滤...',
    'dash.graph.retry': '重试',
    'dash.graph.node.title': '节点',
    'dash.graph.node.relations': '关系数',
    'dash.graph.node.mass': '质量',
    'dash.graph.node.labels': '标签',
    'dash.graph.node.content': '内容',
    'dash.graph.concepts': '概念分布',
    'dash.graph.clusters': '聚类',
    'dash.graph.edge.similar': '相似',
    'dash.graph.edge.related': '关联',
    'dash.graph.edge.contradicts': '矛盾',
    'dash.graph.edge.precedes': '先于',
    'dash.graph.edge.contains': '包含',
    'dash.graph.mode.overview': '总览',
    'dash.graph.mode.observe': '观测',
    'dash.graph.mode.hint': '总览=聚类折叠为星域, 点击下钻(选择性展示); 观测=全量仪器视图',
    'dash.graph.kpi.expanded': '展开',
    'dash.graph.kpi.collapseAll': '收起全部',
    'dash.graph.super.ungrouped': '未分组',
    'dash.graph.super.clickToExpand': '点击展开下钻',
    'dash.graph.super.clickToCollapse': '点击收起',
    // Dashboard - Memories
    'dash.mem.title': '记忆',
    'dash.mem.tabAll': '全部',
    'dash.mem.tabMemories': '记忆',
    'dash.mem.tabDocs': '文档',
    'dash.mem.searchResultSuffix': '条搜索结果',
    'dash.mem.docSuffix': '条文档段落',
    'dash.mem.memorySuffix': '条记忆',
    'dash.mem.contentSuffix': '条内容',
    'dash.mem.totalPrefix': '共',
    'dash.mem.storeMemory': '存储记忆',
    'dash.mem.storePlaceholder': '输入要存储为记忆的内容...',
    'dash.mem.storing': '存储中...',
    'dash.mem.searchPlaceholder': '输入关键词，自动搜索...',
    'dash.mem.filter': '筛选',
    'dash.mem.search': '搜索',
    'dash.mem.timeRange': '时间范围',
    'dash.mem.rangeAll': '全部',
    'dash.mem.rangeToday': '今天',
    'dash.mem.rangeWeek': '本周',
    'dash.mem.rangeMonth': '本月',
    'dash.mem.sortBy': '排序方式',
    'dash.mem.sortNewest': '最新优先',
    'dash.mem.sortOldest': '最早优先',
    'dash.mem.labels': '标签',
    'dash.mem.labelsSelected': '已选',
    'dash.mem.score': '分数',
    'dash.mem.tierPrimary': '◆ 核心',
    'dash.mem.tierHub': '★ 枢纽',
    'dash.mem.tierExperiential': '◷ 经历',
    'dash.mem.tierContext': '○ 上下文',
    'dash.mem.saving': '保存中...',
    'dash.mem.save': '保存',
    'dash.mem.cancel': '取消',
    'dash.mem.copied': '已Copy ✓',
    'dash.mem.edit': '编辑',
    'dash.mem.delete': '永久删除',
    'dash.mem.deleteConfirm': '永久删除这条记忆？\n记忆本身和它的关联关系都会被彻底移除，无法恢复。\n如果只是想让它失效、以后还能恢复，请改用「遗忘」。',
    'dash.mem.deleteFailed': '删除失败',
    'dash.mem.forget': '遗忘',
    'dash.mem.forgetFailed': '遗忘失败',
    'dash.mem.forgetHint': '标记失效，之后可恢复',
    'dash.mem.deleteHint': '彻底移除，不可恢复',
    'dash.mem.storeDeduped': '检测到重复记忆，已自动去重',
    'dash.mem.storeExists': '该记忆已存在',
    'dash.mem.storeOk': '记忆已存储',
    'dash.mem.storeFailed': '存储失败',
    'dash.mem.emptySearchPrefix': '未找到与',
    'dash.mem.emptySearchSuffix': '相关的记忆',
    'dash.mem.emptySearchHint': '尝试换一个关键词，或清除筛选条件',
    'dash.mem.emptyFilter': '当前筛选条件下没有匹配的记忆',
    'dash.mem.emptyTitle': '暂无记忆',
    'dash.mem.emptyHint': '存储您的第一条记忆开始使用',
    'dash.mem.pageLabel': '第',
    'dash.mem.pageUnit': '条',
    'dash.mem.prevPage': '上一页',
    'dash.mem.nextPage': '下一页',
    // Guide
    'guide.title': '快速上手指南',
    'guide.subtitle': '5 步完成 Epicode 集成。从注册到语义搜索和 MCP 接入，只需几分钟。',
    'guide.step1.title': '1. 获取 API Key',
    'guide.step1.desc': '注册账号后自动获得 API Key，或通过登录接口获取。',
    'guide.step2.title': '2. 存储第一条记忆',
    'guide.step2.desc': '通过 remember 端点存储记忆，系统自动进行嵌入、分类和空间放置。',
    'guide.step3.title': '3. 语义搜索',
    'guide.step3.desc': '用自然语言查询记忆，获取语义相似度排序的结果。',
    'guide.step4.title': '4. 通过 MCP 接入',
    'guide.step4.desc': 'AI 代理通过 MCP 统一入口调用工具：这里用 memory 工具的 search 操作检索记忆。',
    'guide.step5.title': '5. 给记忆空间起个名字（可选）',
    'guide.step5.desc': '名字只是这个记忆空间的称呼，随时可改，不作为任何功能的门槛。',
    'guide.terminalTitle': '终端',
    'guide.mcpTitle': 'MCP 协议接入',
    'guide.mcpDesc': '推荐 AI 代理使用 MCP 协议，一次性接入 7 个工具、30 个操作',
    'guide.viewApiDocs': '查看完整 API 文档',
    'guide.copy': '复制',
    'guide.copied': '已复制',
    // Docs page
    'docs.title': 'API 文档',
    'docs.introPrefix': '完整的 RESTful API 参考。受保护 API 支持 ',
    'docs.introSuffix': ' 请求头或 HttpOnly 会话 cookie；若同时提供，两者必须属于同一账号。不要把 API Key 放入 URL。',
    'docs.copied': '已复制',
    'docs.copyFullUrl': '复制完整 URL',
    'docs.viewGuide': '查看快速上手指南',
    // Docs page - API_SECTIONS
    'docs.section.auth.title': '认证',
    'docs.section.auth.desc': '用户注册、登录与退出',
    'docs.section.auth.ep1.desc': '注册新用户',
    'docs.section.auth.ep2.desc': '登录并设置 HttpOnly 会话 cookie；响应体不返回 API Key',
    'docs.section.auth.ep3.desc': '退出登录：清除会话 cookie',
    'docs.section.memory.title': '记忆操作',
    'docs.section.memory.desc': '核心记忆 CRUD 与搜索',
    'docs.section.memory.ep1.desc': '存储一条记忆（自动嵌入 + 分类 + 空间放置）',
    'docs.section.memory.ep2.desc': '搜索记忆（mode 支持 default、hybrid、exact、semantic、space4）',
    'docs.section.memory.ep3.desc': '深度回忆（语义 + 知识图谱关联）',
    'docs.section.memory.ep6.desc': '记忆时间线',
    'docs.section.memory.ep7.desc': '永久删除单条记忆(连同关联关系,不可恢复;强制规则与身份锚点记忆会被拒绝)',
    'docs.section.memory.ep8.desc': '批量永久删除记忆(不可恢复)',
    'docs.section.memory.epForget.desc': '遗忘单条记忆(可恢复:标记失效并降低重要度,可用 memory_restore 恢复)',
    'docs.section.stats.title': '统计与图谱',
    'docs.section.stats.desc': '用户统计与知识图谱',
    'docs.section.stats.ep1.desc': '获取用户统计信息',
    'docs.section.stats.ep2.desc': '导出完整知识图谱',
    'docs.section.stats.ep3.desc': '图谱分析报告',
    'docs.section.stats.ep4.desc': '查询节点的知识图谱关系',
    'docs.section.protocol.title': '响应协议',
    'docs.section.protocol.desc': '与传输层正交的结构化记忆响应及协议规范',
    'docs.section.protocol.ep1.desc': '获取规范 SMRP 1.0 说明（公开 HTML）',
    'docs.section.identity.title': '名字',
    'docs.section.identity.desc': '记忆空间的名字：随时可改，不是任何功能的门槛',
    'docs.section.identity.ep1.desc': '读取当前名字',
    'docs.section.identity.ep2.desc': '设置名字（与 PUT /v1/identity 等价，可重复调用）',
    'docs.section.identity.ep3.desc': '设置或修改名字',
    'docs.section.subaccount.title': '子账户',
    'docs.section.subaccount.desc': '团队访问',
    'docs.section.subaccount.ep1.desc': '获取子账户列表',
    'docs.section.subaccount.ep2.desc': '创建子账户',
    'docs.section.subaccount.ep3.desc': '撤销子账户',
    'docs.section.mcp.title': 'MCP 协议',
    'docs.section.mcp.desc': 'JSON-RPC 2.0 统一入口，7 个工具、30 个操作',
    'docs.section.mcp.ep1.desc': 'MCP 统一入口（所有工具通过此端点调用；工具名 + operation 选择具体操作）',
    'docs.section.mcp.ep2.desc': 'feedback — 提交搜索/召回结果反馈',
    // SMRP Protocol page
    'smrp.title': 'SMRP',
    'smrp.subtitle': 'Structured Memory Response Protocol',
    'smrp.heroLeadPrefix': '结构化记忆响应协议。记忆返回携带',
    'smrp.heroTier': '角色（tier）',
    'smrp.heroLeadMid1': '、',
    'smrp.heroSource': '来路（source）',
    'smrp.heroLeadMid2': '与',
    'smrp.heroTopology': '拓扑位置（topology）',
    'smrp.heroLeadSuffix': '，而非扁平同质列表。Epicode 制定的记忆响应语义层行业标准。',
    'smrp.meta.version': '版本 1.0 Final',
    'smrp.meta.specBy': '规范者 Epicode / 大卫',
    'smrp.meta.category': '分类 记忆系统响应协议（实现无关）',
    'smrp.meta.orthogonal': '与传输层（MCP/REST）正交',
    'smrp.whyTitle': '为什么需要 SMRP',
    'smrp.consequence.primary.title': '无法区分主次',
    'smrp.consequence.primary.desc': '哪些直接命中、哪些关联拓展，调用方无从得知，只能按 score 猜。',
    'smrp.consequence.emergence.title': '涌现被黑箱化',
    'smrp.consequence.emergence.desc': '图谱关联、簇归属、枢纽性——能体现"记忆如何组织"的信号，返回时被抹平。',
    'smrp.consequence.score.title': '分数不可解释',
    'smrp.consequence.score.desc': 'score 0.87 是纯向量相似度，还是加了重要性加权？调用方无法据此决策。',
    'smrp.envelope': '信封结构',
    'smrp.envelopeLeadPrefix': '每个 SMRP 响应是一个信封对象，包含三段：',
    'smrp.envelopeProtocol': '（固定契约）·',
    'smrp.envelopeData': '（工具特定）·',
    'smrp.envelopeStatus': '（引擎快照）。',
    'smrp.tierTitle': 'Tier · 角色分层（核心）',
    'smrp.tier.primary.def': '直接命中查询意图的高置信结果',
    'smrp.tier.primary.use': '优先采纳，作为直接答案',
    'smrp.tier.contextual.def': '搜索中低于直接命中阈值；回忆中可能由关联扩展纳入',
    'smrp.tier.contextual.use': '作为推理背景，佐证或拓展',
    'smrp.tier.experiential.def': '由经历性质标签或元数据识别，不依赖相似度',
    'smrp.tier.experiential.use': '作为经历参照，供后续推理复用',
    'smrp.tier.hub.def': '同时被直接命中与关联扩展命中',
    'smrp.tier.hub.use': '高价值，常作跨域桥梁或主题入口',
    'smrp.placementTitle': '安置副产物 — 最大的能力跃迁',
    'smrp.betterTitle': '为什么这样更好',
    'smrp.benefit.consumer.who': '消费者（智能体）',
    'smrp.benefit.consumer.point': '一套解析心智模型跨工具复用；tier 让"区别对待"成为可能；source 让结果可解释可调试。',
    'smrp.benefit.implementer.who': '实现者（后端）',
    'smrp.benefit.implementer.point': '零性能代价——协议要求的都是引擎已算的副产物；渐进采用，保留旧字段无破坏。',
    'smrp.benefit.industry.who': '行业',
    'smrp.benefit.industry.point': '填补"记忆返回无标准"空白；不同后端按 SMRP 暴露可横向比较；涌现从单系统黑箱变行业知识。',
    'smrp.engReasonTitle': '工程根本理由：结构而非动态说明',
    'smrp.principlesTitle': '设计原则',
    'smrp.principle.p1.title': 'P1 副产物优先',
    'smrp.principle.p1.desc': '优先暴露已计算的副产物；禁止为协议引入新锁/新 I/O。',
    'smrp.principle.p2.title': 'P2 实现无关',
    'smrp.principle.p2.desc': '不假设特定存储/几何/算法；特有信息归入 topology 扩展点。',
    'smrp.principle.p3.title': 'P3 解析可预测',
    'smrp.principle.p3.desc': '固定 schema；空值合法；一套心智模型解析所有工具响应。',
    'smrp.principle.p6.title': 'P6 显式优于隐式',
    'smrp.principle.p6.desc': '影响消费者决策的信号 MUST 显式给出。',
    'smrp.ctaTitle': '获取完整规范',
    'smrp.ctaButton': '查看完整规范',
    'smrp.ctaApiRef': 'API 参考',
    'smrp.ctaPublic': '公开端点 · 返回 HTML 规范全文',
    // SMRP body paragraphs
    'smrp.body.whyLeadPre': '现今的向量数据库与 RAG 检索器，响应一律是',
    'smrp.body.whyLeadBold': '扁平同质的 top-k 列表',
    'smrp.body.whyLeadMid': '：',
    'smrp.body.whyLeadPost': '。每条结果地位平等、来源不明、结构扁平。这带来三个后果：',
    'smrp.body.gapPre': 'SMRP 填补的空白：传输有 MCP，调用有 function calling，唯独',
    'smrp.body.gapBold': '"记忆返回该长什么样"无标准',
    'smrp.body.gapPost': '。SMRP 补这一层。',
    'smrp.body.tierMustPre': '每条记忆 MUST 标注 tier。tier 来自实现者已计算的检索信号，',
    'smrp.body.tierMustBold': '零额外推理',
    'smrp.body.tierMustPost': '——这让智能体能"区别对待"不同角色的记忆。',
    'smrp.body.placementPre': '写入类工具 MUST 交还',
    'smrp.body.placementBold1': '安置副产物',
    'smrp.body.placementMid': '：消费者创建一条记忆后，立刻知道它"住进了社区的哪个位置"——落在哪层、加入哪个簇、共享了几个顶点、建了几条关联。这是从"存了"到"理解了它住哪"的跃迁。这些副产物在写入流水线内已是局部变量，',
    'smrp.body.placementBold2': '零额外计算',
    'smrp.body.placementPost': '。',
    'smrp.body.engReasonPre': '逐条动态"解释"每条记忆来路，会在高并发下因锁争用塌方。结构化分桶是',
    'smrp.body.engReasonBold': '映射不是计算',
    'smrp.body.engReasonPost': '——检索信号在流水线已算好，映射成 tier 是纯内存 O(1)、无锁无 I/O。SMRP 因此同时拿到"可解释"与"高并发"。',
    'smrp.body.ctaPre': 'SMRP 分两个一致性等级：',
    'smrp.body.ctaMid': '（信封 + tier + source + create 安置）·',
    'smrp.body.ctaPost': '（+ topology + metrics + score_notes）。',
    'smrp.body.sourceIndependent': 'source 记录每条结果的实际检索来源，与 tier 独立：例如 exact 为 bm25、hybrid 为 hybrid、semantic 为 vector、space4 为 space4；default 按实际命中的检索来源报告。experiential tier 则由经历性质标签判定。',
    // Benchmarks page
    'bench.title': '性能基准测试',
    'bench.intro': 'Epicode在资源受限环境下的真实性能表现。所有延迟数据基于生产环境实测（2026年6月），容量数据为模型推算。',
    'bench.spec.server': '服务器',
    'bench.spec.embedModel': '嵌入模型',
    'bench.spec.embedModelValue': 'ONNX Runtime(本地)',
    'bench.spec.storage': '存储引擎',
    'bench.spec.storageValue': 'SQLite + HNSW索引',
    'bench.spec.runtime': '运行时',
    'bench.metric.globalMemories': '全球记忆',
    'bench.metric.activeUsers': '活跃用户',
    'bench.metric.mcpTools': 'MCP 操作',
    'bench.live.title': '浏览器实测延迟',
    'bench.live.desc': '以下为您当前浏览器到 epicode.cn 的真实往返延迟（页面加载时实测 5 次 /health）',
    'bench.live.measuring': '测量中…',
    'bench.live.failed': '实测不可用',
    'bench.base.badge': '引擎内部基线 · 单线程',
    'bench.metric.unitRecords': '条',
    'bench.metric.unitItems': '个',
    'bench.metric.unitPeople': '人',
    'bench.latency.title': 'API延迟分布',
    'bench.latency.subtitle': '各核心端点的延迟百分位（毫秒）',
    'bench.throughput.title': '记忆容量vs吞吐量',
    'bench.throughput.subtitle': '随记忆数量增长的QPS与延迟变化趋势',
    'bench.throughput.labelFormatter': '{n}条记忆',
    'bench.throughput.legendLatency': '延迟p50(ms)',
    'bench.graph.title': '知识图谱扩展性',
    'bench.graph.subtitle': '图谱构建、搜索与深度回忆随节点数的耗时（毫秒）',
    'bench.graph.labelFormatter': '{n}节点',
    'bench.graph.legendBuild': '图谱构建',
    'bench.graph.legendSearch': '搜索',
    'bench.graph.legendRecall': '深度回忆',
    'bench.embedBatch.title': '嵌入批量吞吐量',
    'bench.embedBatch.subtitle': '不同批处理大小的吞吐量与延迟权衡',
    'bench.embedBatch.legendThroughput': '吞吐量/s',
    'bench.embedBatch.legendLatency': '延迟(ms)',
    'bench.smrp.title': 'SMRP结构化响应实测',
    'bench.smrp.badge': '生产实测·v1.0',
    'bench.smrp.desc': 'SMRP协议结构化返回的真实延迟与有效性',
    'bench.smrp.latencyTitle': 'SMRP工具延迟（毫秒）',
    'bench.smrp.recallNote': 'memory_recall p50=1498ms（深度关联扩展+分桶，固有重，未入图）',
    'bench.smrp.structTitle': '结构有效性（全部✓）',
    'bench.smrp.struct.space_stats': 'capacity.ports_assigned',
    'bench.smrp.struct.memory_search': 'tiers四桶分层',
    'bench.smrp.struct.memory_recall': 'tiers+clusters_touched',
    'bench.smrp.struct.memory_get': 'topology+relations_summary',
    'bench.smrp.struct.knowledge_relations': 'graph_view',
    'bench.smrp.struct.memory_create': 'placement安置副产物',
    'bench.smrp.createTitle': 'memory_create安置副产物（实测）',
    'bench.smrp.conclusion': '结论：轻量工具与协议前持平，证明status段与结构化零开销',
    'bench.beir.title': '标准信息检索评估',
    'bench.beir.desc': '基于BEIR SciFact精简集的标准IR指标',
    'bench.beir.ndcgTitle': 'NDCG@10（排序质量）',
    'bench.beir.fullMetrics': '完整指标',
    'bench.beir.metric.ndcg': '排序质量',
    'bench.beir.metric.mrr': '第一命中倒数排名',
    'bench.beir.metric.recall': '前10召回率',
    'bench.beir.metric.precision': '前5精确率',
    'bench.beir.metric.avgLatencyLabel': '平均延迟',
    'bench.beir.metric.avgLatency': '含HNSW+BM25+rerank全链路',
    'bench.beir.method': '方法：50篇科学论文摘要存入空间，20条查询评估',
    'bench.kpi.title': '关键性能指标',
    'bench.kpi.createDesc': '含ONNX嵌入计算',
    'bench.kpi.searchDesc': 'HNSW 1024维语义搜索',
    'bench.kpi.feedbackDesc': '反馈提交',
    'bench.kpi.env': '测试环境: 2vCPU/4GB/Rust/SQLite WAL/ONNX Runtime',
  },
  en: {
    // Common
    'common.retry': 'Retry',
    'common.close': 'Close',
    'common.backHome': 'Back to Home',
    'common.closeMenu': 'Close menu',
    'common.openMenu': 'Open menu',
    'common.showPassword': 'Show password',
    'common.hidePassword': 'Hide password',
    'common.or': 'or',
    // Navigation
    'nav.home': 'Home',
    'nav.quickStart': 'Quick Start',
    'nav.docs': 'Docs',
    'nav.benchmarks': 'Benchmarks',
    'nav.console': 'Console',
    'nav.getStarted': 'Get Started',
    'nav.overview': 'Overview',
    'nav.memories': 'Memories',
    'nav.graph': 'Knowledge Graph',
    'nav.subAccounts': 'Sub Accounts',
    'nav.logout': 'Logout',
    'nav.ariaHome': 'Epicode Home',
    // Footer
    'footer.brand': 'Epicode — AI Memory Operating System',
    'footer.tagline': 'Give AI an unforgettable memory',
    'footer.docs': 'Documentation',
    'footer.quickStart': 'Quick Start',
    'footer.apiDocs': 'API Docs',
    'footer.mcpProtocol': 'SMRP Protocol',
    'footer.benchmarks': 'Benchmarks',
    'footer.community': 'Links',
    'footer.copyright': '© 2025 Epicode. All rights reserved.',
    'footer.contact': 'Contact',
    // Home - Hero
    'home.hero.title': 'Epicode',
    'home.hero.taglineZh': '给 AI 一个永不遗忘的记忆',
    'home.hero.taglineEn': 'Give AI an unforgettable memory',
    'home.hero.ctaPrimary': 'Try Now',
    'home.hero.ctaSecondary': 'View Documentation',
    'home.hero.ctaTertiary': 'Quick Start',
    'home.hero.crossDevice': 'Give your AI cross-device power',
    'home.crossDevice.title': 'Give your AI cross-device power',
    'home.crossDevice.desc': 'One memory, every device. No matter where you are or which AI agent you use, Epicode keeps experience at your side.',
    'home.hero.stat1Label': 'Registered Users',
    'home.hero.stat2Label': 'Memories Stored',
    'home.hero.stat3Label': 'MCP operations',
    // Marquee
    'home.marquee.1': 'Vector Memory',
    'home.marquee.2': 'Semantic Search',
    'home.marquee.3': 'Knowledge Graph',
    'home.marquee.4': 'MCP Integration',
    'home.marquee.5': 'Cross-Endpoint',
    'home.marquee.6': 'Lifecycle',
    'home.marquee.7': 'API Key Auth',
    // Features
    'home.features.title': 'Four Pillars of Memory',
    'home.features.subtitle': 'Epicode provides foundational infrastructure for AI long-term memory',
    'home.feature1.title': 'Vector Memory Store',
    'home.feature1.desc': 'Persistent vector storage for AI memories. Every piece of information is embedded, indexed, and retrievable across sessions.',
    'home.feature1.link': 'Learn more',
    'home.feature2.title': '4D Retrieval',
    'home.feature2.desc': 'Memories live in a 4D space with a log₂ time axis; retrieval ranks by era and geometric proximity — a query bridges to labels, then diffuses over the vertex-sharing graph. On a production account: +0.10 mean nDCG on time-anchored queries (5/5 seeds), 74 : 28 from three blind LLM judges on real queries.',
    'home.feature2.link': 'Learn more',
    'home.feature3.title': 'Knowledge Graph',
    'home.feature3.desc': 'Automatic relationship extraction creates a living graph of interconnected memories, enabling deep recall and contextual understanding.',
    'home.feature3.link': 'Learn more',
    'home.feature4.title': 'MCP Integration',
    'home.feature4.desc': '7 MCP tools (30 operations) provide unified access to memory operations. Standardized protocol for any AI agent to store, search, and recall.',
    'home.feature4.link': 'Learn more',
    // QuickStart
    'home.quickStart.title': 'Start in Minutes',
    'home.quickStart.desc': 'Integrate Epicode into your AI agent with just a few lines of code.',
    'home.quickStart.feat1': 'Async support with automatic retry',
    'home.quickStart.feat2': 'Type-safe client with full TypeScript',
    'home.quickStart.feat3': 'Zero configuration required',
    // Capabilities
    'home.cap.title': 'Six Built-in Capabilities',
    'home.cap.subtitle': 'Pre-configured capabilities that work out of the box',
    'home.cap1.name': 'Smart Memory Access',
    'home.cap1.desc': '记忆智能存取',
    'home.cap2.name': 'Auto Maintenance',
    'home.cap2.desc': '自动维护循环',
    'home.cap3.name': 'Graph Navigation',
    'home.cap3.desc': '知识图谱导航',
    'home.cap4.name': 'Context Management',
    'home.cap4.desc': '上下文管理',
    'home.cap5.name': 'Quality Control',
    'home.cap5.desc': '质量自控',
    'home.cap6.name': 'System Overview',
    'home.cap6.desc': '系统全览',
    // CTA
    'home.cta.title': 'Ready to Give Your AI Memory?',
    'home.cta.subtitle': 'Start building persistent AI experiences today.',
    'home.cta.button': 'Get Started Free',
    'home.cta.note': 'No credit card required. Free tier includes 1,000 memories.',
    // CrossDevice steps
    'home.crossDevice.step1Title': 'Office - Cursor',
    'home.crossDevice.step1Desc': 'Automatically accumulate experience while coding: architecture decisions, bug fixes, lessons learned',
    'home.crossDevice.step2Title': 'Epicode Cloud Memory',
    'home.crossDevice.step2Desc': 'Unified access via MCP protocol, all experience synced to spatial memory in real time',
    'home.crossDevice.step3Title': 'Home - opencode',
    'home.crossDevice.step3Desc': 'Open any terminal, ctx_load restores full project context in one click',
    'home.crossDevice.step4Title': 'Mobile - API Calls',
    'home.crossDevice.step4Desc': 'Retrieve memories anytime via REST API, seamless cross-device handoff',
    'home.crossDevice.caption': 'ctx_load → restore project context → memory_search → precise recall → continue working',
    // Login
    'login.title': 'Sign In',
    'login.subtitle': 'Enter your credentials to access the console',
    'login.username': 'Username',
    'login.password': 'Password',
    'login.submit': 'Sign In',
    'login.registerLink': "Don't have an account? Register",
    'login.error': 'Invalid username or password',
    // Register
    'register.title': 'Create Account',
    'register.subtitle': 'Register for Epicode API access',
    'register.username': 'Choose a username',
    'register.password': 'Create password',
    'register.confirmPassword': 'Confirm password',
    'register.inviteCode': 'Invite code (optional)',
    'register.submit': 'Create Account',
    'register.loginLink': 'Already have an account? Sign In',
    'register.passwordMismatch': 'Passwords do not match',
    'register.passwordWeak': 'Weak',
    'register.passwordFair': 'Fair',
    'register.passwordGood': 'Good',
    'register.passwordStrong': 'Strong',
    'register.errorFillFields': 'Please fill in all required fields',
    'register.errorFailed': 'Registration failed, please try again',
    'register.errorInviteCode': 'Invalid or expired invite code',
    'register.errorPasswordShort': 'Password must be at least 6 characters',
    // Dashboard
    'dash.loadingSync': 'Syncing memory space',
    // Dashboard - Sub Accounts
    'dash.sub.title': 'Sub-Accounts',
    'dash.sub.subtitle': 'Manage team access under your main account',
    'dash.sub.managementUnavailable': 'Sub-account management unavailable',
    'dash.sub.subAccountNoManageDesc': 'Sub-accounts cannot manage other sub-accounts. This feature is for main accounts only.',
    'dash.sub.parentAccount': 'Belongs to main account: ',
    'dash.sub.mainAccountLabel': 'Main Account: ',
    'dash.sub.mainAccountOwnership': 'You own all sub-accounts. Sub-accounts cannot create their own sub-accounts or modify this account.',
    'dash.sub.planLabel': 'Plan: ',
    'dash.sub.roleOwner': 'Owner',
    'dash.sub.roleOwnerDesc': 'Full management access',
    'dash.sub.createAction': 'Create Sub-Account',
    'dash.sub.createTitle': 'New Sub-Account',
    'dash.sub.belongTo': 'Belongs to: ',
    'dash.sub.placeholderUserId': 'User ID',
    'dash.sub.placeholderPassword': 'Password',
    'dash.sub.creating': 'Creating...',
    'dash.sub.create': 'Create',
    'dash.sub.inheritNotice': 'Sub-accounts inherit your plan quota and cannot create their own sub-accounts.',
    'dash.sub.emptyHint': 'No sub-accounts yet. Create one for your team.',
    'dash.sub.colUser': 'User',
    'dash.sub.colPlan': 'Plan',
    'dash.sub.colMemories': 'Memories',
    'dash.sub.colCreatedAt': 'Created',
    'dash.sub.rowSubAccountLabel': 'Sub-Account',
    'dash.sub.revokeConfirmPrefix': 'Revoke sub-account',
    'dash.sub.revokeConfirmSuffix': '? This will permanently delete all their memories.',
    // Dashboard - Sub Accounts RBAC
    'dash.sub.colRole': 'Role',
    'dash.sub.roleAdmin': 'Admin',
    'dash.sub.roleDeveloper': 'Developer',
    'dash.sub.roleTester': 'Tester',
    'dash.sub.roleViewer': 'Viewer',
    'dash.sub.roleAdminDesc': 'Full ops delegate · incl. sub-account & role management',
    'dash.sub.roleDeveloperDesc': 'Full data access · memory CRUD / keys / themes / output control',
    'dash.sub.roleTesterDesc': 'Read & write · no delete / management',
    'dash.sub.roleViewerDesc': 'Read-only · search / graph / stats',
    'dash.sub.roleSelectLabel': 'Assign role',
    'dash.sub.changeRoleConfirm': 'Change role of "{user}" to {role}? Takes effect immediately.',
    'dash.sub.roleChanged': 'Role updated',
    'dash.sub.matrixTitle': 'Permission Matrix',
    'dash.sub.matrixPermRead': 'Memory Read',
    'dash.sub.matrixPermWrite': 'Memory Write',
    'dash.sub.matrixPermDelete': 'Memory Delete',
    'dash.sub.matrixPermSubaccount': 'Sub-account Manage',
    'dash.sub.matrixPermApikey': 'API Key Manage',
    'dash.sub.matrixPermTheme': 'Theme Custom',
    'dash.sub.matrixPermOutput': 'Output Control',
    'dash.sub.matrixPermEdit': 'Permission Edit',
    'dash.sub.matrixOwnerCol': 'Owner',
    // Dashboard - Overview
    'dash.overview.welcome': 'Welcome back',
    'dash.overview.welcome_comma': ', ',
    'dash.overview.retry': 'Retry',
    'dash.overview.memories': 'Memories',
    'dash.overview.cap': 'Limit',
    'dash.overview.main_account': 'Main Account',
    'dash.overview.sub_account': 'Sub-Account',
    'dash.overview.enabled': 'Enabled',
    'dash.overview.not_configured': 'Not configured',
    'dash.overview.online': 'Online',
    'dash.overview.refresh_invite': 'Refresh invite code',
    'dash.overview.memory_trend': 'Memory Growth (30 days)',
    'dash.overview.api_trend': 'API Calls (30 days)',
    'dash.overview.total': 'Total',
    'dash.overview.times': 'times',
    'dash.overview.label_distribution': 'Label Distribution',
    'dash.overview.memory_age': 'Memory Age Distribution',
    'dash.overview.cluster_overview_prefix': 'Cluster Overview (',
    'dash.overview.cluster_overview_suffix': ' clusters)',
    'dash.overview.cluster': 'Cluster',
    'dash.overview.nodes': 'nodes',
    'dash.overview.recent_memories': 'Recent Memories',
    'dash.overview.view_all': 'View All',
    'dash.overview.no_memories': 'No memories yet',
    // Dashboard - Graph
    'dash.graph.title': 'Knowledge Graph',
    'dash.graph.stats.nodes': 'nodes',
    'dash.graph.stats.edges': 'edges',
    'dash.graph.stats.clusters': 'clusters',
    'dash.graph.stats.highways': 'highways',
    'dash.graph.lod.label': 'edge strength floor: weaker edges hidden (LOD)',
    'dash.graph.filter.placeholder': 'Filter...',
    'dash.graph.retry': 'Retry',
    'dash.graph.node.title': 'Node',
    'dash.graph.node.relations': 'Relations',
    'dash.graph.node.mass': 'Mass',
    'dash.graph.node.labels': 'Labels',
    'dash.graph.node.content': 'Content',
    'dash.graph.concepts': 'Concept Distribution',
    'dash.graph.clusters': 'Clusters',
    'dash.graph.edge.similar': 'Similar',
    'dash.graph.edge.related': 'Related',
    'dash.graph.edge.contradicts': 'Contradicts',
    'dash.graph.edge.precedes': 'Precedes',
    'dash.graph.edge.contains': 'Contains',
    'dash.graph.mode.overview': 'Overview',
    'dash.graph.mode.observe': 'Observe',
    'dash.graph.mode.hint': 'Overview = clusters folded as constellations, click to drill in (selective display); Observe = full instrument view',
    'dash.graph.kpi.expanded': 'expanded',
    'dash.graph.kpi.collapseAll': 'Collapse all',
    'dash.graph.super.ungrouped': 'Ungrouped',
    'dash.graph.super.clickToExpand': 'Click to drill in',
    'dash.graph.super.clickToCollapse': 'Click to collapse',
    // Dashboard - Memories
    'dash.mem.title': 'Memories',
    'dash.mem.tabAll': 'All',
    'dash.mem.tabMemories': 'Memories',
    'dash.mem.tabDocs': 'Docs',
    'dash.mem.searchResultSuffix': 'search results',
    'dash.mem.docSuffix': 'doc segments',
    'dash.mem.memorySuffix': 'memories',
    'dash.mem.contentSuffix': 'items',
    'dash.mem.totalPrefix': 'Total',
    'dash.mem.storeMemory': 'Store Memory',
    'dash.mem.storePlaceholder': 'Enter content to store as memory...',
    'dash.mem.storing': 'Storing...',
    'dash.mem.searchPlaceholder': 'Type to search...',
    'dash.mem.filter': 'Filter',
    'dash.mem.search': 'Search',
    'dash.mem.timeRange': 'Time Range',
    'dash.mem.rangeAll': 'All',
    'dash.mem.rangeToday': 'Today',
    'dash.mem.rangeWeek': 'This Week',
    'dash.mem.rangeMonth': 'This Month',
    'dash.mem.sortBy': 'Sort',
    'dash.mem.sortNewest': 'Newest First',
    'dash.mem.sortOldest': 'Oldest First',
    'dash.mem.labels': 'Labels',
    'dash.mem.labelsSelected': 'selected',
    'dash.mem.score': 'Score',
    'dash.mem.tierPrimary': '◆ Primary',
    'dash.mem.tierHub': '★ Hub',
    'dash.mem.tierExperiential': '◷ Experiential',
    'dash.mem.tierContext': '○ Context',
    'dash.mem.saving': 'Saving...',
    'dash.mem.save': 'Save',
    'dash.mem.cancel': 'Cancel',
    'dash.mem.copied': 'Copied ✓',
    'dash.mem.edit': 'Edit',
    'dash.mem.delete': 'Delete permanently',
    'dash.mem.deleteConfirm': 'Permanently delete this memory?\nThe memory and all of its relations will be removed and cannot be recovered.\nTo make it inactive but recoverable, use "Forget" instead.',
    'dash.mem.deleteFailed': 'Failed to delete',
    'dash.mem.forget': 'Forget',
    'dash.mem.forgetFailed': 'Failed to forget',
    'dash.mem.forgetHint': 'Mark inactive; can be restored later',
    'dash.mem.deleteHint': 'Remove completely; cannot be undone',
    'dash.mem.storeDeduped': 'Duplicate detected, auto-deduped',
    'dash.mem.storeExists': 'Memory already exists',
    'dash.mem.storeOk': 'Memory stored',
    'dash.mem.storeFailed': 'Failed to store',
    'dash.mem.emptySearchPrefix': 'No memories found for "',
    'dash.mem.emptySearchSuffix': '"',
    'dash.mem.emptySearchHint': 'Try a different keyword or clear filters',
    'dash.mem.emptyFilter': 'No memories match current filters',
    'dash.mem.emptyTitle': 'No memories yet',
    'dash.mem.emptyHint': 'Store your first memory to get started',
    'dash.mem.pageLabel': 'Page ',
    'dash.mem.pageUnit': '',
    'dash.mem.prevPage': 'Prev',
    'dash.mem.nextPage': 'Next',
    // Guide
    'guide.title': 'Quick Start Guide',
    'guide.subtitle': 'Integrate Epicode in 5 steps. From registration to semantic search and MCP in minutes.',
    'guide.step1.title': '1. Get API Key',
    'guide.step1.desc': 'Get your API Key automatically after registering, or via the login endpoint.',
    'guide.step2.title': '2. Store First Memory',
    'guide.step2.desc': 'Store memories via the remember endpoint; the system auto-embeds, classifies, and places them.',
    'guide.step3.title': '3. Semantic Search',
    'guide.step3.desc': 'Query memories in natural language with semantic similarity ranking.',
    'guide.step4.title': '4. Connect over MCP',
    'guide.step4.desc': 'AI agents call tools through the MCP entry: here the memory tool with operation search.',
    'guide.step5.title': '5. Name the Space (Optional)',
    'guide.step5.desc': 'The name is just a label for the memory space. Change it any time; nothing is gated on it.',
    'guide.terminalTitle': 'Terminal',
    'guide.mcpTitle': 'MCP Protocol',
    'guide.mcpDesc': 'MCP protocol recommended for AI agents — 7 tools and 30 operations in one go',
    'guide.viewApiDocs': 'View full API docs',
    'guide.copy': 'Copy',
    'guide.copied': 'Copied',
    // Docs page
    'docs.title': 'API Documentation',
    'docs.introPrefix': 'Complete RESTful API reference. Protected APIs accept the ',
    'docs.introSuffix': ' header or an HttpOnly session cookie; if both are sent, they must belong to the same account. Never put an API key in a URL.',
    'docs.copied': 'Copied',
    'docs.copyFullUrl': 'Copy full URL',
    'docs.viewGuide': 'View quick start guide',
    // Docs page - API_SECTIONS
    'docs.section.auth.title': 'Authentication',
    'docs.section.auth.desc': 'User registration, login and logout',
    'docs.section.auth.ep1.desc': 'Register a new user',
    'docs.section.auth.ep2.desc': 'Login sets an HttpOnly session cookie; the response body does not include an API key',
    'docs.section.auth.ep3.desc': 'Log out: clears the session cookie',
    'docs.section.memory.title': 'Memory Operations',
    'docs.section.memory.desc': 'Core memory CRUD and search',
    'docs.section.memory.ep1.desc': 'Store a memory (auto-embed + classify + spatial placement)',
    'docs.section.memory.ep2.desc': 'Search memories (mode: default, hybrid, exact, semantic or space4)',
    'docs.section.memory.ep3.desc': 'Deep recall (semantic + knowledge-graph association)',
    'docs.section.memory.ep6.desc': 'Memory timeline',
    'docs.section.memory.ep7.desc': 'Permanently delete a memory and its relations (irreversible; enforced rules and identity anchors are refused)',
    'docs.section.memory.ep8.desc': 'Permanently delete memories in batch (irreversible)',
    'docs.section.memory.epForget.desc': 'Forget a memory (recoverable: marks it superseded and lowers importance; restore with memory_restore)',
    'docs.section.stats.title': 'Stats & Graph',
    'docs.section.stats.desc': 'User statistics and knowledge graph',
    'docs.section.stats.ep1.desc': 'Get user statistics',
    'docs.section.stats.ep2.desc': 'Export the full knowledge graph',
    'docs.section.stats.ep3.desc': 'Graph analysis report',
    'docs.section.stats.ep4.desc': 'Query a node\'s knowledge-graph relations',
    'docs.section.protocol.title': 'Response Protocols',
    'docs.section.protocol.desc': 'Transport-independent structured memory responses and protocol specification',
    'docs.section.protocol.ep1.desc': 'Fetch the canonical SMRP 1.0 specification (public HTML)',
    'docs.section.identity.title': 'Name',
    'docs.section.identity.desc': 'The memory space name: changeable at any time, gates nothing',
    'docs.section.identity.ep1.desc': 'Get the current name',
    'docs.section.identity.ep2.desc': 'Set the name (same as PUT /v1/identity; callable again)',
    'docs.section.identity.ep3.desc': 'Set or change the name',
    'docs.section.subaccount.title': 'Sub-Accounts',
    'docs.section.subaccount.desc': 'Team access',
    'docs.section.subaccount.ep1.desc': 'Get sub-account list',
    'docs.section.subaccount.ep2.desc': 'Create a sub-account',
    'docs.section.subaccount.ep3.desc': 'Revoke a sub-account',
    'docs.section.mcp.title': 'MCP Protocol',
    'docs.section.mcp.desc': 'JSON-RPC 2.0 unified entry, 7 tools / 30 operations',
    'docs.section.mcp.ep1.desc': 'MCP unified entry (all tools invoked via this endpoint; tool name + operation picks the operation)',
    'docs.section.mcp.ep2.desc': 'feedback — submit search/recall result feedback',
    // SMRP Protocol page
    'smrp.title': 'SMRP',
    'smrp.subtitle': 'Structured Memory Response Protocol',
    'smrp.heroLeadPrefix': 'A structured memory response protocol. Memory responses carry ',
    'smrp.heroTier': 'role (tier)',
    'smrp.heroLeadMid1': ', ',
    'smrp.heroSource': 'provenance (source)',
    'smrp.heroLeadMid2': ', and ',
    'smrp.heroTopology': 'topological position (topology)',
    'smrp.heroLeadSuffix': ' — not flat homogeneous lists. An industry-standard semantic layer for memory responses, authored by Epicode.',
    'smrp.meta.version': 'Version 1.0 Final',
    'smrp.meta.specBy': 'Spec by Epicode / David',
    'smrp.meta.category': 'Category: Memory system response protocol (implementation-agnostic)',
    'smrp.meta.orthogonal': 'Orthogonal to transport (MCP/REST)',
    'smrp.whyTitle': 'Why SMRP',
    'smrp.consequence.primary.title': 'No priority distinction',
    'smrp.consequence.primary.desc': 'Callers cannot tell which results are direct hits versus associative expansions — they can only guess by score.',
    'smrp.consequence.emergence.title': 'Emergence black-boxed',
    'smrp.consequence.emergence.desc': 'Graph relations, cluster membership, hub centrality — signals that show "how memory is organized" — are flattened on return.',
    'smrp.consequence.score.title': 'Uninterpretable scores',
    'smrp.consequence.score.desc': 'Is score 0.87 pure vector similarity, or importance-weighted? Callers cannot decide based on it.',
    'smrp.envelope': 'Envelope Structure',
    'smrp.envelopeLeadPrefix': 'Every SMRP response is an envelope object with three segments: ',
    'smrp.envelopeProtocol': ' (fixed contract) ·',
    'smrp.envelopeData': ' (tool-specific) ·',
    'smrp.envelopeStatus': ' (engine snapshot).',
    'smrp.tierTitle': 'Tier · Role Stratification (Core)',
    'smrp.tier.primary.def': 'High-confidence results that directly match the query intent',
    'smrp.tier.primary.use': 'Adopt first as direct answers',
    'smrp.tier.contextual.def': 'Below the direct-hit threshold in search; may be included through association in recall',
    'smrp.tier.contextual.use': 'Use as reasoning context, for corroboration or extension',
    'smrp.tier.experiential.def': 'Identified by experience-class labels or metadata, independent of similarity',
    'smrp.tier.experiential.use': 'Use as experience reference for later reasoning',
    'smrp.tier.hub.def': 'Hit by both direct match and associative expansion simultaneously',
    'smrp.tier.hub.use': 'High value; often a cross-domain bridge or topic entry point',
    'smrp.placementTitle': 'Placement Side-Products — The Biggest Capability Leap',
    'smrp.betterTitle': 'Why This Is Better',
    'smrp.benefit.consumer.who': 'Consumers (agents)',
    'smrp.benefit.consumer.point': 'One parsing mental model reused across tools; tier enables "differential treatment"; source makes results explainable and debuggable.',
    'smrp.benefit.implementer.who': 'Implementers (backend)',
    'smrp.benefit.implementer.point': 'Zero performance cost — the protocol only requires side-products the engine already computes; adopt incrementally, keep legacy fields with no breakage.',
    'smrp.benefit.industry.who': 'Industry',
    'smrp.benefit.industry.point': 'Fills the "no standard for memory responses" gap; different backends exposing via SMRP become comparable; emergence moves from single-system black boxes to industry knowledge.',
    'smrp.engReasonTitle': 'The Engineering Reason: Structure Over Dynamic Explanation',
    'smrp.principlesTitle': 'Design Principles',
    'smrp.principle.p1.title': 'P1 Side-Products First',
    'smrp.principle.p1.desc': 'Expose already-computed side-products first; never introduce new locks/I/O for the protocol.',
    'smrp.principle.p2.title': 'P2 Implementation-Agnostic',
    'smrp.principle.p2.desc': 'Do not assume specific storage/geometry/algorithms; put idiosyncratic info into the topology extension point.',
    'smrp.principle.p3.title': 'P3 Predictable Parsing',
    'smrp.principle.p3.desc': 'Fixed schema; null values are valid; one mental model parses all tool responses.',
    'smrp.principle.p6.title': 'P6 Explicit Over Implicit',
    'smrp.principle.p6.desc': 'Signals that affect consumer decisions MUST be given explicitly.',
    'smrp.ctaTitle': 'Get the Full Spec',
    'smrp.ctaButton': 'View full spec',
    'smrp.ctaApiRef': 'API Reference',
    'smrp.ctaPublic': 'public endpoint · returns full HTML spec',
    // SMRP body paragraphs
    'smrp.body.whyLeadPre': 'Today\'s vector databases and RAG retrievers always return a ',
    'smrp.body.whyLeadBold': 'flat homogeneous top-k list',
    'smrp.body.whyLeadMid': ': ',
    'smrp.body.whyLeadPost': '. Every result has equal status, unknown provenance, and flat structure. This has three consequences:',
    'smrp.body.gapPre': 'The gap SMRP fills: transport has MCP, invocation has function calling, yet only ',
    'smrp.body.gapBold': '"what a memory response should look like" has no standard',
    'smrp.body.gapPost': '. SMRP fills this layer.',
    'smrp.body.tierMustPre': 'Every memory MUST be tagged with a tier. The tier comes from retrieval signals the implementer has already computed — ',
    'smrp.body.tierMustBold': 'zero extra inference',
    'smrp.body.tierMustPost': ' — letting agents "treat differently" memories of different roles.',
    'smrp.body.placementPre': 'Write-class tools MUST return ',
    'smrp.body.placementBold1': 'placement side-products',
    'smrp.body.placementMid': ': after creating a memory, the consumer immediately knows "where it lives in the community" — which layer, which cluster it joined, how many vertices it shares, how many relations were formed. This is the leap from "stored" to "understood where it lives". These side-products are already local variables in the write pipeline — ',
    'smrp.body.placementBold2': 'zero extra computation',
    'smrp.body.placementPost': '.',
    'smrp.body.engReasonPre': 'Dynamically "explaining" each memory\'s provenance per-item would collapse under lock contention at high concurrency. Structured bucketing is ',
    'smrp.body.engReasonBold': 'mapping, not computation',
    'smrp.body.engReasonPost': ' — retrieval signals are already computed in the pipeline; mapping to a tier is pure in-memory O(1), lock-free and I/O-free. SMRP thus gets both "explainable" and "high-concurrency".',
    'smrp.body.ctaPre': 'SMRP has two conformance levels: ',
    'smrp.body.ctaMid': ' (envelope + tier + source + create placement) ·',
    'smrp.body.ctaPost': ' (+ topology + metrics + score_notes).',
    'smrp.body.sourceIndependent': 'source records each result’s actual retrieval provenance and is independent of tier: for example, exact uses bm25, hybrid uses hybrid, semantic uses vector, and space4 uses space4; default reports the sources that actually matched. The experiential tier is determined by experience-class labels.',
    // Benchmarks page
    'bench.title': 'Performance Benchmarks',
    'bench.intro': 'Real performance under constrained resources. All latency data from production (June 2026).',
    'bench.spec.server': 'Server',
    'bench.spec.embedModel': 'Embed Model',
    'bench.spec.embedModelValue': 'ONNX Runtime (local)',
    'bench.spec.storage': 'Storage',
    'bench.spec.storageValue': 'SQLite + HNSW Index',
    'bench.spec.runtime': 'Runtime',
    'bench.metric.globalMemories': 'Global Memories',
    'bench.metric.activeUsers': 'Active Users',
    'bench.metric.mcpTools': 'MCP operations',
    'bench.live.title': 'Live Browser Measured Latency',
    'bench.live.desc': 'Real round-trip latency from your browser to epicode.cn (5x /health probes on page load)',
    'bench.live.measuring': 'measuring…',
    'bench.live.failed': 'probe unavailable',
    'bench.base.badge': 'Engine Internal Baseline · Single-thread',
    'bench.metric.unitRecords': 'records',
    'bench.metric.unitItems': 'items',
    'bench.metric.unitPeople': 'users',
    'bench.latency.title': 'API Latency Distribution',
    'bench.latency.subtitle': 'Latency percentiles per endpoint (ms)',
    'bench.throughput.title': 'Capacity vs Throughput',
    'bench.throughput.subtitle': 'QPS and latency trends by memory count',
    'bench.throughput.labelFormatter': '{n} memories',
    'bench.throughput.legendLatency': 'Latency p50 (ms)',
    'bench.graph.title': 'Knowledge Graph Scalability',
    'bench.graph.subtitle': 'Build, search, recall time by node count (ms)',
    'bench.graph.labelFormatter': '{n} nodes',
    'bench.graph.legendBuild': 'Graph Build',
    'bench.graph.legendSearch': 'Search',
    'bench.graph.legendRecall': 'Deep Recall',
    'bench.embedBatch.title': 'Embedding Batch Throughput',
    'bench.embedBatch.subtitle': 'Throughput/latency tradeoff by batch size',
    'bench.embedBatch.legendThroughput': 'Throughput/s',
    'bench.embedBatch.legendLatency': 'Latency (ms)',
    'bench.smrp.title': 'SMRP Structured Response',
    'bench.smrp.badge': 'Production · v1.0',
    'bench.smrp.desc': 'Real latency and validity of SMRP structured responses',
    'bench.smrp.latencyTitle': 'SMRP Tool Latency (ms)',
    'bench.smrp.recallNote': 'memory_recall p50=1498ms (deep expansion, not charted)',
    'bench.smrp.structTitle': 'Structural Validity (all ✓)',
    'bench.smrp.struct.space_stats': 'capacity.ports_assigned',
    'bench.smrp.struct.memory_search': 'tier-based bucketing',
    'bench.smrp.struct.memory_recall': 'tiers + clusters_touched',
    'bench.smrp.struct.memory_get': 'topology + relations_summary',
    'bench.smrp.struct.knowledge_relations': 'graph_view',
    'bench.smrp.struct.memory_create': 'placement side-product',
    'bench.smrp.createTitle': 'memory_create Placement (measured)',
    'bench.smrp.conclusion': 'Conclusion: lightweight tools match pre-protocol latency, zero overhead proven',
    'bench.beir.title': 'Standard IR Evaluation',
    'bench.beir.desc': 'Standard IR metrics on BEIR SciFact',
    'bench.beir.ndcgTitle': 'NDCG@10 (ranking quality)',
    'bench.beir.fullMetrics': 'Full Metrics',
    'bench.beir.metric.ndcg': 'Ranking Quality',
    'bench.beir.metric.mrr': 'MRR',
    'bench.beir.metric.recall': 'Recall@10',
    'bench.beir.metric.precision': 'P@5',
    'bench.beir.metric.avgLatencyLabel': 'Avg Latency',
    'bench.beir.metric.avgLatency': 'Full pipeline including HNSW+BM25+rerank',
    'bench.beir.method': 'Method: 50 abstracts indexed, 20 queries evaluated',
    'bench.kpi.title': 'Key Performance Metrics',
    'bench.kpi.createDesc': 'Including ONNX embedding',
    'bench.kpi.searchDesc': 'HNSW 1024-dim semantic search',
    'bench.kpi.feedbackDesc': 'Feedback submission',
    'bench.kpi.env': 'Test env: 2vCPU/4GB/Rust/SQLite WAL/ONNX Runtime',
  },
};
