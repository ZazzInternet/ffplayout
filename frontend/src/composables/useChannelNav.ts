import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

export interface ChannelSection {
    /** Matches `meta.section` of the routes that belong to this section. */
    key: string
    /** Route name the section opens. */
    route: string
    label: string
    icon: string
}

/** The sections of a channel and links into them. */
export function useChannelNav() {
    const { t } = useI18n()
    const route = useRoute()
    const authStore = useAuth()
    const configStore = useConfig()

    const sections = computed<ChannelSection[]>(() => {
        const items = [
            { key: 'player', route: 'player', label: t('button.player'), icon: 'bi-play-btn' },
            { key: 'media', route: 'media', label: t('button.media'), icon: 'bi-collection-play' },
            { key: 'graphics', route: 'graphics-live', label: t('graphicsPage.title'), icon: 'bi-layers' },
            { key: 'logging', route: 'logging', label: t('button.logging'), icon: 'bi-journal-text' },
        ]

        if (authStore.role !== 'user') {
            items.push({ key: 'settings', route: 'configure-channel', label: t('nav.settings'), icon: 'bi-sliders' })
        }

        return items
    })

    /** The channel of the current page, if it belongs to one. */
    const channel = computed(() => {
        if (route.meta.area !== 'channel') return undefined

        return configStore.channels.find((item) => String(item.id) === route.params.channel)
    })

    const activeSection = computed(() => sections.value.find((section) => section.key === route.meta.section))

    function sectionLink(section: string, channelId: number) {
        return { name: section, params: { channel: channelId } }
    }

    /** The same page in another channel. */
    function switchLink(channelId: number) {
        if (route.meta.area !== 'channel' || !route.name) return sectionLink('player', channelId)

        return { name: route.name, params: { ...route.params, channel: channelId }, query: route.query }
    }

    return { sections, channel, activeSection, sectionLink, switchLink }
}
