import { createRouter, createWebHistory, type RouteLocation, type RouteRecordRaw } from 'vue-router'
import HomeView from '@/views/HomeView.vue'
import LoginView from '@/views/LoginView.vue'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

const ADMINS = ['global_admin', 'channel_admin']
const LAST_CHANNEL_KEY = 'channel'

function first(value: unknown): string | undefined {
    const single = Array.isArray(value) ? value[0] : value

    return typeof single === 'string' ? single : undefined
}

/** The channel of an address from before channels were part of the path. */
function legacyChannel(to: RouteLocation): string {
    let saved: string | null = null

    try {
        saved = localStorage.getItem(LAST_CHANNEL_KEY)
    } catch {
        // The first channel is used when storage is blocked.
    }

    const channel = first(to.query.channel) ?? saved ?? '1'

    return /^\d+$/.test(channel) ? channel : '1'
}

/** Redirects an address like `/player?channel=2` to the page of that channel. */
function toChannel(name: string) {
    return (to: RouteLocation) => {
        const query = { ...to.query }
        delete query.channel

        return { name, params: { channel: legacyChannel(to) }, query }
    }
}

// Everything that belongs to one channel lives below `/channel/<id>`.
const channelRoutes: RouteRecordRaw[] = [
    { path: '', redirect: { name: 'player' } },
    {
        path: 'player',
        name: 'player',
        component: () => import('@/views/PlayerView.vue'),
        meta: { section: 'player' },
    },
    {
        path: 'media',
        name: 'media',
        component: () => import('@/views/MediaView.vue'),
        meta: { section: 'media' },
    },
    {
        path: 'graphics',
        component: () => import('@/views/GraphicsView.vue'),
        meta: { section: 'graphics' },
        children: [
            {
                path: '',
                name: 'graphics-live',
                component: () => import('@/components/graphics/GraphicsControl.vue'),
            },
            { path: 'text', name: 'graphics-text', component: () => import('@/views/MessageView.vue') },
            {
                path: 'logo',
                name: 'graphics-logo',
                component: () => import('@/components/graphics/ProgramLogoEditor.vue'),
            },
            {
                path: 'settings',
                name: 'graphics-settings',
                component: () => import('@/components/graphics/GraphicsCacheSettings.vue'),
            },
        ],
    },
    {
        path: 'logs',
        name: 'logging',
        component: () => import('@/views/LoggingView.vue'),
        meta: { section: 'logging' },
    },
    {
        path: 'settings',
        component: () => import('@/views/ConfigureView.vue'),
        meta: { section: 'settings', roles: ADMINS },
        children: [
            { path: '', redirect: { name: 'configure-channel' } },
            {
                path: 'channel',
                name: 'configure-channel',
                component: () => import('@/components/config/ConfigChannel.vue'),
            },
            {
                path: 'playout',
                name: 'configure-general',
                component: () => import('@/components/config/ConfigGeneral.vue'),
            },
            // Live inputs moved to the media view; their log level is on the playout page.
            { path: 'ingest', name: 'configure-ingest', redirect: { name: 'configure-general' } },
            {
                path: 'audio',
                name: 'configure-audio',
                component: () => import('@/components/config/ConfigAudio.vue'),
            },
            {
                path: 'recording',
                name: 'configure-recording',
                component: () => import('@/components/config/ConfigRecording.vue'),
            },
            {
                path: 'outputs',
                name: 'configure-outputs',
                component: () => import('@/components/config/ConfigOutputs.vue'),
            },
        ],
    },
]

// Settings of the installation and of the signed-in user, independent of a channel.
const settingsRoutes: RouteRecordRaw[] = [
    // The gear in the header opens the overview of the server.
    { path: '', redirect: { name: 'settings-status' } },
    {
        path: 'account',
        name: 'settings-account',
        component: () => import('@/components/settings/SettingsAccount.vue'),
    },
    {
        path: 'appearance',
        name: 'settings-appearance',
        component: () => import('@/components/settings/SettingsAppearance.vue'),
    },
    {
        path: 'channels',
        name: 'settings-channels',
        component: () => import('@/components/settings/SettingsChannels.vue'),
        meta: { roles: ['global_admin'] },
    },
    {
        path: 'users',
        name: 'settings-users',
        component: () => import('@/components/settings/SettingsUsers.vue'),
        meta: { roles: ['global_admin'] },
    },
    {
        path: 'notifications',
        name: 'settings-notifications',
        component: () => import('@/components/config/ConfigGlobal.vue'),
        meta: { roles: ['global_admin'] },
    },
    {
        path: 'ai',
        name: 'settings-ai',
        component: () => import('@/components/config/ConfigAi.vue'),
        meta: { roles: ['global_admin'] },
    },
    {
        path: 'status',
        name: 'settings-status',
        component: () => import('@/components/settings/SettingsStatus.vue'),
    },
]

// Addresses from before the channel and the system settings were separated.
const legacyRoutes: RouteRecordRaw[] = [
    { path: '/player', redirect: toChannel('player') },
    { path: '/media', redirect: toChannel('media') },
    { path: '/message', redirect: toChannel('graphics-text') },
    { path: '/graphics', redirect: toChannel('graphics-live') },
    { path: '/graphics/text', redirect: toChannel('graphics-text') },
    { path: '/graphics/logo', redirect: toChannel('graphics-logo') },
    { path: '/graphics/settings', redirect: toChannel('graphics-settings') },
    { path: '/logging', redirect: toChannel('logging') },
    { path: '/configure', redirect: toChannel('configure-channel') },
    { path: '/configure/channel', redirect: toChannel('configure-channel') },
    { path: '/configure/general', redirect: toChannel('configure-general') },
    { path: '/configure/ingest', redirect: toChannel('configure-ingest') },
    { path: '/configure/audio', redirect: toChannel('configure-audio') },
    { path: '/configure/recording', redirect: toChannel('configure-recording') },
    { path: '/configure/outputs', redirect: toChannel('configure-outputs') },
    { path: '/configure/preview', redirect: toChannel('configure-outputs') },
    {
        // Web pages are managed in the media view, next to the other media.
        path: '/configure/web',
        redirect: (to) => ({
            name: 'media',
            params: { channel: legacyChannel(to) },
            query: { section: 'web' },
        }),
    },
    { path: '/configure/user', redirect: { name: 'settings-account' } },
    { path: '/configure/global', redirect: { name: 'settings-notifications' } },
]

const router = createRouter({
    history: createWebHistory(import.meta.env.BASE_URL),
    routes: [
        {
            path: '/moq/player',
            name: 'moq-player',
            component: () => import('@/views/MoqPlayerView.vue'),
            meta: { public: true, showHeader: false },
        },
        {
            path: '/login',
            name: 'login',
            component: LoginView,
            meta: { public: true, showHeader: false },
        },
        {
            path: '/verification',
            name: 'verification',
            component: () => import('@/views/VerificationView.vue'),
            meta: { public: true, showHeader: false },
        },
        {
            path: '/init',
            name: 'init',
            component: () => import('@/views/InitView.vue'),
            meta: { public: true, showHeader: false },
        },
        {
            path: '/',
            name: 'home',
            component: HomeView,
            meta: { showHeader: true, area: 'home' },
        },
        {
            path: '/channel/:channel(\\d+)',
            meta: { showHeader: true, area: 'channel' },
            children: channelRoutes,
        },
        {
            path: '/settings',
            component: () => import('@/views/SettingsView.vue'),
            meta: { showHeader: true, area: 'settings' },
            children: settingsRoutes,
        },
        ...legacyRoutes,
        { path: '/:pathMatch(.*)*', redirect: { name: 'home' } },
    ],
})

router.beforeEach(async (to) => {
    const auth = useAuth()
    const configStore = useConfig()

    if (to.name === 'home') {
        const setupResponse = await fetch('/api/setup').catch(() => undefined)
        if (setupResponse?.ok && (await setupResponse.json()).required) {
            return { name: 'init' }
        }
    }

    await auth.inspectToken()

    const isVerificationRoute = to.name === 'verification'
    const isPublicRoute = to.meta.public === true

    if (isVerificationRoute) {
        if (auth.isLogin) {
            return { name: 'home' }
        }
        if (!auth.verificationPending) {
            return { name: 'login' }
        }
        return
    }

    if (!auth.isLogin && !isPublicRoute) {
        return { name: 'login' }
    }

    if (auth.isLogin && to.name === 'login') {
        return { name: 'home' }
    }

    if (!isPublicRoute) {
        const channelParam = first(to.params.channel)
        const channelId = channelParam ? Number(channelParam) : undefined

        await configStore.configInit(channelId)

        if (channelId !== undefined) {
            // A channel that does not exist or is not assigned to this user.
            if (configStore.channels[configStore.i]?.id !== channelId) {
                return { name: 'home' }
            }

            try {
                localStorage.setItem(LAST_CHANNEL_KEY, String(channelId))
            } catch {
                // Only old addresses without a channel depend on this.
            }
        }
    }

    const allowedRoles = to.meta.roles as string[] | undefined

    if (allowedRoles && !allowedRoles.includes(auth.role)) {
        return { name: 'home' }
    }

    return
})

export default router
