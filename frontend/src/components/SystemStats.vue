<script setup lang="ts">
import { computed, ref, onBeforeUnmount, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useEventSource } from '@vueuse/core'

import { stringFormatter } from '@/composables/helper'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'

defineProps<{
    /** A single narrow card, for the overview. */
    compact?: boolean
}>()

const { fileSize } = stringFormatter()
const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()

function eventUrl() {
    return `/data/event/${configStore.channels[configStore.i]?.id}?endpoint=system&uuid=${authStore.uuid}`
}

const streamUrl = ref(eventUrl())

const { status, data, error, close } = useEventSource(streamUrl, [], {
    autoReconnect: {
        retries: -1,
        delay: 1000,
        onFailed() {
            indexStore.sseConnected = false
        },
    },
})

const errorCounter = ref(0)
const defaultStat = {
    cpu: { cores: 1, usage: 0.0 },
    load: { one: 0.0, five: 0.0, fifteen: 0.0 },
    memory: { total: 0.0, used: 0.0, process: 0.0 },
    network: { name: '', current_in: 0.0, current_out: 0.0, total_in: 0.0, total_out: 0.0 },
    storage: { path: '', total: 0.0, free: 0.0 },
    swap: { total: 0.0, used: 0.0, free: 0.0 },
    system: { name: '', kernel: '', version: '', ffp_version: '' },
} as SystemStatistics

const sysStat = ref(defaultStat)
const loaded = ref(false)

onBeforeUnmount(() => {
    close()
    indexStore.sseConnected = false
})

watch([status, error], async () => {
    if (status.value === 'OPEN') {
        indexStore.sseConnected = true
        errorCounter.value = 0
    } else {
        indexStore.sseConnected = false
        errorCounter.value += 1
        sysStat.value = defaultStat
        loaded.value = false

        if (errorCounter.value > 15) {
            await authStore.obtainUuid()
            streamUrl.value = eventUrl()
            errorCounter.value = 0
        }
    }
})

watch([data], () => {
    if (data.value) {
        try {
            sysStat.value = JSON.parse(data.value)
            loaded.value = true
        } catch {
            indexStore.sseConnected = true
        }
    }
})

function percent(used: number, total: number) {
    if (!(total > 0)) return 0

    return Math.min(100, Math.max(0, (used / total) * 100))
}

interface Meter {
    key: string
    label: string
    icon: string
    percent: number
    value: string
    detail: string
}

const meters = computed<Meter[]>(() => {
    const stat = sysStat.value
    const list: Meter[] = [
        {
            key: 'cpu',
            label: t('system.cpu'),
            icon: 'bi-cpu',
            percent: Math.min(100, Math.max(0, stat.cpu.usage)),
            value: `${stat.cpu.usage.toFixed(0)}%`,
            detail: `${stat.cpu.cores} ${t('system.cores')} · ${t('system.load')} ${stat.load.one} / ${stat.load.five} / ${stat.load.fifteen}`,
        },
        {
            key: 'memory',
            label: t('system.memory'),
            icon: 'bi-memory',
            percent: percent(stat.memory.used, stat.memory.total),
            value: `${fileSize(stat.memory.used)} / ${fileSize(stat.memory.total)}`,
            detail: `${t('system.process')}: ${fileSize(stat.memory.process)}`,
        },
    ]

    if (stat.swap.total > 0) {
        list.push({
            key: 'swap',
            label: t('system.swap'),
            icon: 'bi-arrow-left-right',
            percent: percent(stat.swap.used, stat.swap.total),
            value: `${fileSize(stat.swap.used)} / ${fileSize(stat.swap.total)}`,
            detail: `${t('system.free')}: ${fileSize(stat.swap.free)}`,
        })
    }

    if (stat.storage?.path) {
        const used = stat.storage.total - stat.storage.free

        list.push({
            key: 'storage',
            label: t('system.storage'),
            icon: 'bi-hdd',
            percent: percent(used, stat.storage.total),
            value: `${fileSize(used)} / ${fileSize(stat.storage.total)}`,
            detail: `${t('system.free')}: ${fileSize(stat.storage.free)} · ${stat.storage.path}`,
        })
    }

    return list
})

function level(value: number) {
    if (value >= 90) return 'is-critical'
    if (value >= 75) return 'is-high'

    return ''
}

const systemName = computed(() => [sysStat.value.system.name, sysStat.value.system.version].filter(Boolean).join(' '))
</script>
<template>
    <div class="system-stats" :class="{ 'is-compact': compact }" :aria-busy="!loaded">
        <div class="stat-head">
            <div class="min-w-0">
                <div class="font-semibold truncate">{{ systemName || t('settings.status') }}</div>
                <div v-if="sysStat.system.kernel && !compact" class="text-sm text-base-content/60 truncate">
                    {{ sysStat.system.kernel }}
                </div>
            </div>
            <span v-if="sysStat.system.ffp_version" class="version">ffplayout v{{ sysStat.system.ffp_version }}</span>
        </div>

        <div class="stat-grid">
            <div v-for="meter in meters" :key="meter.key" class="stat-tile">
                <div class="flex items-baseline gap-2">
                    <i :class="meter.icon" class="text-base-content/60" aria-hidden="true" />
                    <span class="font-semibold">{{ meter.label }}</span>
                    <span class="ms-auto tabular-nums text-sm">{{ loaded ? meter.value : '—' }}</span>
                </div>
                <div
                    class="meter"
                    role="meter"
                    :aria-label="meter.label"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    :aria-valuenow="Math.round(meter.percent)"
                >
                    <div class="meter-fill" :class="level(meter.percent)" :style="{ width: `${meter.percent}%` }" />
                </div>
                <div v-if="!compact" class="text-sm text-base-content/60 wrap-anywhere">
                    {{ meter.detail }}
                </div>
            </div>

            <div v-if="sysStat.network" class="stat-tile">
                <div class="flex items-baseline gap-2">
                    <i class="bi-hdd-network text-base-content/60" aria-hidden="true" />
                    <span class="font-semibold">{{ t('system.network') }}</span>
                    <span v-if="sysStat.network.name" class="ms-auto text-sm text-base-content/60">
                        {{ sysStat.network.name }}
                    </span>
                </div>
                <div class="flex flex-wrap gap-x-5 gap-y-1 tabular-nums text-sm">
                    <span :title="t('system.in')">
                        <i class="bi-arrow-down text-success" aria-hidden="true" />
                        <span class="sr-only">{{ t('system.in') }}</span>
                        {{ fileSize(sysStat.network.current_in) }}
                    </span>
                    <span :title="t('system.out')">
                        <i class="bi-arrow-up text-accent" aria-hidden="true" />
                        <span class="sr-only">{{ t('system.out') }}</span>
                        {{ fileSize(sysStat.network.current_out) }}
                    </span>
                </div>
                <div v-if="!compact" class="text-sm text-base-content/60">
                    {{ t('system.total') }}: {{ fileSize(sysStat.network.total_in) }} {{ t('system.in') }} ·
                    {{ fileSize(sysStat.network.total_out) }} {{ t('system.out') }}
                </div>
            </div>
        </div>
    </div>
</template>
<style scoped>
.system-stats {
    display: flex;
    flex-direction: column;
    gap: 1rem;
}

.stat-head {
    display: flex;
    align-items: center;
    gap: 0.75rem;
}

.version {
    flex: none;
    margin-left: auto;
    padding: 0.125rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-base-content) 10%, transparent);
    font-size: 12px;
    white-space: nowrap;
}

.stat-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 18rem), 1fr));
    gap: 0.75rem;
}

.stat-tile {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 0;
    padding: 1rem;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 12%, transparent);
    border-radius: 0.75rem;
    background: var(--color-base-100);
}

.meter {
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-base-content) 12%, transparent);
}

.meter-fill {
    height: 100%;
    border-radius: inherit;
    background: var(--color-success);
    transition: width 400ms ease;
}

.meter-fill.is-high {
    background: var(--color-warning);
}

.meter-fill.is-critical {
    background: var(--color-error);
}

.is-compact .stat-grid {
    grid-template-columns: 1fr;
    gap: 0;
}

.is-compact .stat-tile {
    padding: 0.65rem 0;
    border: 0;
    border-top: 1px solid color-mix(in oklab, var(--color-base-content) 10%, transparent);
    border-radius: 0;
    background: transparent;
}

@media (prefers-reduced-motion: reduce) {
    .meter-fill {
        transition: none;
    }
}
</style>
