<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'

import TimeSeriesChart, { type ChartSeries } from '@/components/system/TimeSeriesChart.vue'
import UsageRing from '@/components/system/UsageRing.vue'

import { HISTORY_SECONDS, useSystemStats } from '@/stores/systemStats'

const props = defineProps<{
    /** Larger charts with a scale and more details, for the status page. */
    detailed?: boolean
}>()

const { t } = useI18n()
const stats = useSystemStats()

onMounted(() => stats.acquire())
onBeforeUnmount(() => stats.release())

/** Grows with the history up to its full length, so a fresh page is not mostly empty. */
const MIN_WINDOW = 60

const range = computed(() => {
    const first = stats.history[0]?.at
    const last = stats.history.at(-1)?.at
    const span = first !== undefined && last !== undefined ? (last - first) / 1000 : 0

    return Math.min(HISTORY_SECONDS, Math.max(MIN_WINDOW, Math.ceil(span)))
})

const minutes = computed(() => Math.max(1, Math.round(range.value / 60)))
const chartHeight = computed(() => (props.detailed ? 150 : 64))

function bytes(value: number, digits = 1) {
    if (!(value > 0)) return '0 B'

    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB']
    const exponent = Math.min(units.length - 1, Math.floor(Math.log(value) / Math.log(1024)))
    const scaled = value / 1024 ** exponent

    return `${exponent === 0 ? Math.round(scaled) : scaled.toFixed(digits)} ${units[exponent]}`
}

const rate = (value: number) => `${bytes(value)}/s`
const percentText = (value: number) => `${Math.round(value)}%`

const times = computed(() => stats.history.map((sample) => sample.at))

const cpuSeries = computed<ChartSeries[]>(() => [
    { label: t('system.cpu'), values: stats.history.map((sample) => sample.cpu), color: 'var(--color-accent)' },
])

const memorySeries = computed<ChartSeries[]>(() => [
    { label: t('system.memory'), values: stats.history.map((sample) => sample.memory), color: 'var(--color-info)' },
])

const networkSeries = computed<ChartSeries[]>(() => [
    {
        label: t('system.in'),
        values: stats.history.map((sample) => sample.received),
        color: 'var(--color-success)',
    },
    {
        label: t('system.out'),
        values: stats.history.map((sample) => sample.sent),
        color: 'var(--color-accent)',
        dashed: true,
        fill: false,
    },
])

const cpu = computed(() => stats.current.cpu)
const memory = computed(() => stats.current.memory)
const memoryPercent = computed(() => stats.latest?.memory ?? 0)
const network = computed(() => stats.current.network)
const storage = computed(() => stats.current.storage)
const swap = computed(() => stats.current.swap)

const storageUsed = computed(() => (storage.value ? storage.value.total - storage.value.free : 0))
const storagePercent = computed(() =>
    storage.value && storage.value.total > 0 ? (storageUsed.value / storage.value.total) * 100 : 0,
)
const swapPercent = computed(() => (swap.value.total > 0 ? (swap.value.used / swap.value.total) * 100 : 0))

/** The last reading with a rate, so the values do not flicker to a dash. */
const lastRate = computed(() => {
    for (let index = stats.history.length - 1; index >= 0; index--) {
        const sample = stats.history[index]!

        if (sample.received !== null && sample.sent !== null) return sample
    }

    return undefined
})

function level(value: number) {
    if (value >= 90) return 'text-error'
    if (value >= 75) return 'text-warning'

    return ''
}

const systemName = computed(() => [stats.current.system.name, stats.current.system.version].filter(Boolean).join(' '))
</script>
<template>
    <section class="server" :aria-busy="!stats.loaded">
        <header class="flex flex-wrap items-center gap-x-3 gap-y-1 mb-3">
            <slot name="title" />
            <span v-if="systemName" class="text-sm text-base-content/70">{{ systemName }}</span>
            <span v-if="detailed && stats.current.system.kernel" class="text-sm text-base-content/50">
                {{ stats.current.system.kernel }}
            </span>
            <span v-if="stats.current.system.ffp_version" class="pill">
                ffplayout v{{ stats.current.system.ffp_version }}
            </span>
            <span class="ms-auto flex items-center gap-2 text-xs text-base-content/60">
                <span class="live-dot" :class="{ 'is-live': stats.connected }" aria-hidden="true" />
                {{ stats.connected ? t('system.lastMinutes', { minutes }) : t('system.waiting') }}
            </span>
            <slot name="actions" />
        </header>

        <div class="server-grid" :class="{ 'is-detailed': detailed }">
            <article class="metric">
                <div class="metric-head">
                    <i class="bi-cpu" aria-hidden="true" />
                    <h3>{{ t('system.cpu') }}</h3>
                    <span class="metric-value" :class="level(cpu.usage)">
                        {{ stats.loaded ? percentText(cpu.usage) : '—' }}
                    </span>
                </div>
                <TimeSeriesChart
                    :times="times"
                    :series="cpuSeries"
                    :window="range"
                    :max="100"
                    :format="percentText"
                    :height="chartHeight"
                    :axis="detailed"
                    :label="t('system.cpuChart', { minutes })"
                />
                <p class="metric-foot">
                    {{ cpu.cores }} {{ t('system.cores') }} · {{ t('system.load') }}
                    <span class="tabular-nums"
                        >{{ stats.current.load.one }} / {{ stats.current.load.five }} /
                        {{ stats.current.load.fifteen }}</span
                    >
                </p>
            </article>

            <article class="metric">
                <div class="metric-head">
                    <i class="bi-memory" aria-hidden="true" />
                    <h3>{{ t('system.memory') }}</h3>
                    <span class="metric-value" :class="level(memoryPercent)">
                        {{ stats.loaded ? percentText(memoryPercent) : '—' }}
                    </span>
                </div>
                <TimeSeriesChart
                    :times="times"
                    :series="memorySeries"
                    :window="range"
                    :max="100"
                    :format="percentText"
                    :height="chartHeight"
                    :axis="detailed"
                    :label="t('system.memoryChart', { minutes })"
                />
                <p class="metric-foot">
                    <span class="tabular-nums">{{ bytes(memory.used, 2) }} / {{ bytes(memory.total, 2) }}</span>
                    · {{ t('system.ffplayoutUses', { size: bytes(memory.process) }) }}
                </p>
            </article>

            <article class="metric">
                <div class="metric-head">
                    <i class="bi-hdd-network" aria-hidden="true" />
                    <h3>
                        {{ t('system.network') }}
                        <span v-if="network?.name" class="font-normal text-base-content/60">{{ network.name }}</span>
                    </h3>
                </div>
                <div class="flex flex-wrap gap-x-4 text-sm tabular-nums -mt-1 mb-1">
                    <span>
                        <span class="legend-key" style="border-color: var(--color-success)" aria-hidden="true" />
                        {{ t('system.in') }} <strong>{{ lastRate ? rate(lastRate.received ?? 0) : '—' }}</strong>
                    </span>
                    <span>
                        <span
                            class="legend-key is-dashed"
                            style="border-color: var(--color-accent)"
                            aria-hidden="true"
                        />
                        {{ t('system.out') }} <strong>{{ lastRate ? rate(lastRate.sent ?? 0) : '—' }}</strong>
                    </span>
                </div>
                <TimeSeriesChart
                    :times="times"
                    :series="networkSeries"
                    :window="range"
                    :min-max="1024"
                    binary
                    :format="rate"
                    :height="detailed ? chartHeight : chartHeight - 22"
                    :axis="detailed"
                    :label="t('system.networkChart', { minutes })"
                />
                <p v-if="detailed && network" class="metric-foot">
                    {{ t('system.total') }}: {{ bytes(network.total_in, 2) }} {{ t('system.in') }} ·
                    {{ bytes(network.total_out, 2) }} {{ t('system.out') }}
                </p>
            </article>

            <article class="metric">
                <div class="metric-head">
                    <i class="bi-hdd" aria-hidden="true" />
                    <h3>{{ t('system.storage') }}</h3>
                </div>
                <div class="storage">
                    <UsageRing :value="storagePercent" :label="t('system.storage')" :size="detailed ? 110 : 84" />
                    <dl class="storage-list">
                        <div>
                            <dt>{{ t('system.used') }}</dt>
                            <dd>{{ stats.loaded ? bytes(storageUsed, 2) : '—' }}</dd>
                        </div>
                        <div>
                            <dt>{{ t('system.free') }}</dt>
                            <dd>{{ stats.loaded ? bytes(storage?.free ?? 0, 2) : '—' }}</dd>
                        </div>
                        <div>
                            <dt>{{ t('system.total') }}</dt>
                            <dd>{{ stats.loaded ? bytes(storage?.total ?? 0, 2) : '—' }}</dd>
                        </div>
                    </dl>
                </div>
                <p v-if="storage?.path" class="metric-foot truncate" :title="storage.path">{{ storage.path }}</p>
            </article>

            <article v-if="detailed && swap.total > 0" class="metric">
                <div class="metric-head">
                    <i class="bi-arrow-left-right" aria-hidden="true" />
                    <h3>{{ t('system.swap') }}</h3>
                </div>
                <div class="storage">
                    <UsageRing :value="swapPercent" :label="t('system.swap')" :size="110" />
                    <dl class="storage-list">
                        <div>
                            <dt>{{ t('system.used') }}</dt>
                            <dd>{{ bytes(swap.used, 2) }}</dd>
                        </div>
                        <div>
                            <dt>{{ t('system.free') }}</dt>
                            <dd>{{ bytes(swap.free, 2) }}</dd>
                        </div>
                        <div>
                            <dt>{{ t('system.total') }}</dt>
                            <dd>{{ bytes(swap.total, 2) }}</dd>
                        </div>
                    </dl>
                </div>
            </article>
        </div>
    </section>
</template>
<style scoped>
.server-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr));
    gap: 0.75rem;
}

.server-grid.is-detailed {
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 26rem), 1fr));
    gap: 1rem;
}

.metric {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 0;
    padding: 0.9rem 1rem;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 12%, transparent);
    border-radius: 0.75rem;
    background: var(--color-base-100);
}

.metric-head {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
}

.metric-head > i {
    color: color-mix(in oklab, var(--color-base-content) 60%, transparent);
}

.metric-head > h3 {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.metric-value {
    margin-left: auto;
    font-size: 22px;
    font-weight: 700;
    line-height: 1;
    font-variant-numeric: tabular-nums;
}

.metric-foot {
    margin-top: auto;
    color: color-mix(in oklab, var(--color-base-content) 62%, transparent);
    font-size: 13px;
}

.legend-key {
    display: inline-block;
    width: 14px;
    margin-right: 0.25rem;
    vertical-align: middle;
    border-top: 2px solid;
}

.legend-key.is-dashed {
    border-top-style: dashed;
}

.storage {
    display: flex;
    align-items: center;
    gap: 1rem;
}

.storage-list {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
    font-size: 13px;
}

.storage-list > div {
    display: flex;
    gap: 0.5rem;
}

.storage-list dt {
    min-width: 4rem;
    color: color-mix(in oklab, var(--color-base-content) 62%, transparent);
}

.storage-list dd {
    font-weight: 600;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
}

.pill {
    padding: 0.1rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-base-content) 10%, transparent);
    font-size: 12px;
    white-space: nowrap;
}

.live-dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-base-content) 35%, transparent);
}

.live-dot.is-live {
    background: var(--color-success);
    animation: pulse 2s ease-in-out infinite;
}

@keyframes pulse {
    50% {
        opacity: 0.35;
    }
}

@media (prefers-reduced-motion: reduce) {
    .live-dot.is-live {
        animation: none;
    }
}
</style>
