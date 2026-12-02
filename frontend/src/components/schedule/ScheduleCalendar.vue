<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import ChannelZone from '@/components/channel/ChannelZone.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import { channelWallClock } from '@/composables/channelTime'
import {
    DAY,
    WALL_CLOCK,
    addDays,
    dayBlocks,
    dayEntries,
    entryState,
    formatLength,
    formatWall,
    formatWallRange,
    monthDays,
    timeAt,
    wall,
    weekDays,
    weekdayName,
    type DayBlock,
} from '@/composables/scheduleCalendar'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useLibrary, type ScheduleEntryDraft } from '@/stores/library'
import { usePlaylist } from '@/stores/playlist'

const emit = defineEmits<{
    /** Create an entry, prefilled with a playlist and a time span. */
    add: [entry: ScheduleEntryDraft]
    edit: [entry: ScheduleEntry]
    /** Show the clips of a playlist in the editor. */
    openPlaylist: [id: number]
}>()

const { t, locale } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const library = useLibrary()
const playlistStore = usePlaylist()

const HOUR_PX = 40
const VIEW_KEY = 'schedule-view'
const HOURS = Array.from({ length: 24 }, (_, hour) => hour)

type View = 'week' | 'month'

function savedView(): View {
    try {
        return localStorage.getItem(VIEW_KEY) === 'month' ? 'month' : 'week'
    } catch {
        return 'week'
    }
}

const channel = computed(() => configStore.channels[configStore.i]?.id)
// Weeks start on Sunday where calendars usually do.
const firstWeekday = computed(() => (['pt-br', 'en', 'zh'].includes(locale.value) ? 0 : 1))
const now = ref(channelWallClock(configStore.channelTimezone))
const today = computed(() => wall(now.value).format(DAY))
const view = ref<View>(savedView())
const anchor = ref(today.value)
const segments = ref<TimelineSegment[]>([])
/** What follows the source on air, looked up apart from the days in view. */
const upNext = ref<TimelineSegment>()
const loading = ref(false)
const showPast = ref(false)
const gridBody = ref<HTMLElement>()

const days = computed(() =>
    view.value === 'week' ? weekDays(anchor.value, firstWeekday.value) : monthDays(anchor.value, firstWeekday.value),
)

const title = computed(() => {
    if (view.value === 'month') {
        return formatWall(`${anchor.value}T12:00:00`, locale.value, { month: 'long', year: 'numeric' })
    }

    const first = days.value[0] ?? anchor.value
    const last = days.value[6] ?? anchor.value
    const day = { day: 'numeric', month: 'short' } as const

    return `${formatWall(`${first}T12:00:00`, locale.value, day)} – ${formatWall(`${last}T12:00:00`, locale.value, { ...day, year: 'numeric' })}`
})

let request = 0

async function loadTimeline() {
    const id = channel.value
    const first = days.value[0]
    const last = days.value[days.value.length - 1]

    if (!id || !first || !last || !configStore.usesCalendar) return

    const current = ++request

    loading.value = true

    try {
        const range = await library.timeline(id, `${first}T00:00:00`, `${addDays(last, 1)}T00:00:00`)
        const ahead = await library.timeline(id, range.now, wall(range.now).add(60, 'day').format(WALL_CLOCK))

        if (current !== request) return

        now.value = range.now
        segments.value = range.segments
        upNext.value = ahead.segments[1]
    } catch (error) {
        if (current === request) {
            indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
        }
    } finally {
        if (current === request) loading.value = false
    }
}

watch([channel, days, () => library.version], loadTimeline, { immediate: true })

watch(view, (value) => {
    try {
        localStorage.setItem(VIEW_KEY, value)
    } catch {
        // The view is only remembered where storage is allowed.
    }

    if (value === 'week') scrollToNow()
})

// The line of the current time moves, and an entry that ended frees its place.
const clock = setInterval(() => {
    now.value = channelWallClock(configStore.channelTimezone)
}, 20_000)
const refresh = setInterval(loadTimeline, 60_000)

onBeforeUnmount(() => {
    clearInterval(clock)
    clearInterval(refresh)
})

async function scrollToNow() {
    await nextTick()

    const minutes = wall(now.value).hour() * 60 + wall(now.value).minute()

    gridBody.value?.scrollTo({ top: Math.max(0, (minutes / 60 - 2) * HOUR_PX) })
}

onMounted(scrollToNow)

function move(step: number) {
    anchor.value =
        view.value === 'week'
            ? addDays(anchor.value, step * 7)
            : wall(anchor.value).startOf('month').add(step, 'month').format(DAY)
}

function showToday() {
    anchor.value = today.value
    scrollToNow()
}

function showWeekOf(day: string) {
    anchor.value = day
    view.value = 'week'
}

function playlistOf(segment: TimelineSegment | undefined) {
    return library.byId(segment?.playlist_id)
}

/** Black or white, whichever reads better on `color`. */
function textOn(color: string | undefined): string {
    const hex = /^#[0-9a-f]{6}$/i.test(color ?? '') ? color!.slice(1) : '3b82f6'
    const [red, green, blue] = [0, 2, 4].map((index) => parseInt(hex.slice(index, index + 2), 16))
    const brightness = (red! * 299 + green! * 587 + blue! * 114) / 1000

    return brightness > 150 ? '#111827' : '#ffffff'
}

function blockStyle(block: DayBlock) {
    const color = playlistOf(block.segment)?.color ?? '#6b7280'
    const base = {
        top: `${block.top * 100}%`,
        height: `max(${block.height * 100}%, 6px)`,
    }

    if (block.segment.kind === 'schedule') {
        return { ...base, backgroundColor: color, color: textOn(color) }
    }

    if (block.segment.kind === 'default') {
        return { ...base, backgroundColor: `color-mix(in srgb, ${color} 14%, transparent)` }
    }

    return base
}

function blockLabel(block: DayBlock): string {
    const name = playlistOf(block.segment)?.name ?? t('schedule.filler')
    const range = formatWallRange(block.segment.start, block.segment.end, locale.value)
    const kind =
        block.segment.kind === 'schedule'
            ? t('schedule.kindSchedule')
            : block.segment.kind === 'default'
              ? t('schedule.kindDefault')
              : t('schedule.kindFiller')

    return `${name} · ${kind} · ${range}`
}

/** When the segment of a block starts and ends; days are named when it spans several. */
function blockRange(block: DayBlock): string {
    const { start, end } = block.segment

    return block.startsHere && block.endsHere
        ? `${time(start)} – ${time(end)}`
        : formatWallRange(start, end, locale.value)
}

function time(value: string) {
    return formatWall(value, locale.value, { hour: '2-digit', minute: '2-digit' })
}

function entryOf(segment: TimelineSegment) {
    return library.entries.find((entry) => entry.id === segment.entry_id)
}

function newEntry(start: string, playlistId?: number) {
    emit('add', {
        playlist_id: playlistId ?? library.schedulable[0]?.id ?? 0,
        start_at: start,
        end_at: wall(start).add(1, 'hour').format(WALL_CLOCK),
        weekdays: [],
        repeat_until: null,
        hard_cut: true,
    })
}

function addNow() {
    newEntry(wall(now.value).add(1, 'hour').startOf('hour').format(WALL_CLOCK))
}

/** Choices for a time span of the default playlist, shown where it was clicked. */
const blockMenu = ref<{ x: number; y: number; start: string; playlistId: number } | null>(null)

/**
 * A click on a scheduled block opens its entry. On the default playlist it
 * offers to open that playlist or to schedule something there; on the
 * filler it starts a new entry right away.
 */
function clickBlock(event: MouseEvent, block: DayBlock, day: string) {
    const entry = block.segment.kind === 'schedule' ? entryOf(block.segment) : undefined

    if (entry) {
        emit('edit', entry)
        return
    }

    const column = (event.currentTarget as HTMLElement).parentElement?.getBoundingClientRect()

    if (!column) return

    const start = timeAt(day, (event.clientY - column.top) / column.height)

    if (block.segment.kind === 'default' && block.segment.playlist_id) {
        blockMenu.value = { x: event.clientX, y: event.clientY, start, playlistId: block.segment.playlist_id }
        return
    }

    newEntry(start)
}

function pickFromBlock(action: 'open' | 'schedule') {
    const menu = blockMenu.value

    blockMenu.value = null

    if (!menu) return

    if (action === 'open') {
        emit('openPlaylist', menu.playlistId)
    } else {
        newEntry(menu.start)
    }
}

const legendColor = computed(() => library.defaultPlaylist?.color ?? library.playlists[0]?.color ?? '#3b82f6')

const nowFraction = computed(() => {
    const current = wall(now.value)

    return (current.hour() * 3600 + current.minute() * 60 + current.second()) / 86400
})

const onAir = computed(() => (playlistStore.playoutIsRunning ? playlistStore.onAir : null))
const onAirPlaylist = computed(() => library.byId(onAir.value?.playlist_id))

const entryRows = computed(() => {
    const order = { current: 0, upcoming: 1, past: 2 }
    const rows = library.entries.map((entry) => ({
        entry,
        playlist: library.byId(entry.playlist_id),
        state: entryState(entry, now.value),
    }))

    rows.sort((a, b) => order[a.state] - order[b.state] || a.entry.start_at.localeCompare(b.entry.start_at))

    return rows
})
const pastCount = computed(() => entryRows.value.filter((row) => row.state === 'past').length)
const visibleRows = computed(() => entryRows.value.filter((row) => showPast.value || row.state !== 'past'))

function repeatText(entry: ScheduleEntry): string {
    if (entry.weekdays.length === 0) return t('schedule.repeat_none')

    const names =
        entry.weekdays.length === 7
            ? t('schedule.everyDay')
            : entry.weekdays.map((day) => weekdayName(day, locale.value)).join(', ')
    const until = entry.repeat_until
        ? ` · ${t('schedule.summaryUntil', { date: formatWall(`${entry.repeat_until}T12:00:00`, locale.value, { day: '2-digit', month: '2-digit', year: 'numeric' }) })}`
        : ''

    return `${names}${until}`
}

const deleting = ref<ScheduleEntry | null>(null)

async function removeEntry(confirmed: boolean) {
    const entry = deleting.value

    deleting.value = null

    if (!confirmed || !entry || !channel.value) return

    try {
        await library.removeEntry(channel.value, entry.id)
        indexStore.msgAlert('success', t('schedule.deleted'), 2)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}
</script>
<template>
    <section class="flex flex-col gap-3 p-2">
        <!-- What is on air, and what the calendar does next. -->
        <div
            class="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-base-content/20 bg-base-100 px-4 py-3 shadow-sm"
            role="status"
        >
            <template v-if="!onAir">
                <i class="bi-stop-circle text-xl text-base-content/50" aria-hidden="true" />
                <span class="text-sm text-base-content/70">{{ t('schedule.notRunning') }}</span>
            </template>
            <template v-else>
                <span class="badge badge-error gap-1.5 font-bold text-white">
                    <span class="size-2 animate-pulse rounded-full bg-white" aria-hidden="true" />
                    {{ t('schedule.onAir') }}
                </span>
                <span class="flex min-w-0 items-center gap-2">
                    <span
                        class="size-3 shrink-0 rounded-full"
                        :class="{ 'filler-pattern': onAir.source === 'filler' }"
                        :style="{ backgroundColor: onAirPlaylist?.color }"
                        aria-hidden="true"
                    />
                    <button
                        v-if="onAirPlaylist"
                        type="button"
                        class="link-hover link truncate font-semibold"
                        :title="t('library.openEditor')"
                        @click="emit('openPlaylist', onAirPlaylist.id)"
                    >
                        {{ onAirPlaylist.name }}
                    </button>
                    <span v-else class="font-semibold">
                        {{ onAir.source === 'filler' ? t('schedule.filler') : onAir.playlist_name }}
                    </span>
                    <span class="badge badge-sm badge-ghost">
                        {{
                            t(
                                onAir.source === 'schedule'
                                    ? 'schedule.kindSchedule'
                                    : onAir.source === 'default'
                                      ? 'schedule.kindDefault'
                                      : 'schedule.kindFiller',
                            )
                        }}
                    </span>
                </span>
                <span v-if="onAir.until" class="text-sm text-base-content/70">
                    <i class="bi-arrow-right" aria-hidden="true" />
                    {{
                        t('schedule.nextChange', {
                            time: formatWall(onAir.until, locale, {
                                weekday: 'short',
                                day: '2-digit',
                                month: '2-digit',
                                hour: '2-digit',
                                minute: '2-digit',
                            }),
                            name: upNext ? (playlistOf(upNext)?.name ?? t('schedule.filler')) : '…',
                        })
                    }}
                </span>
                <span v-else class="text-sm text-base-content/70">{{ t('schedule.noChange') }}</span>
                <span v-if="onAir.source === 'filler'" class="text-sm text-warning">
                    <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
                    {{ t('schedule.fillerHint') }}
                </span>
            </template>
        </div>

        <div class="flex flex-wrap items-center gap-2">
            <div class="join">
                <button class="btn btn-sm join-item" @click="showToday">{{ t('schedule.today') }}</button>
                <button
                    class="btn btn-sm join-item"
                    :title="t(view === 'week' ? 'schedule.previousWeek' : 'schedule.previousMonth')"
                    :aria-label="t(view === 'week' ? 'schedule.previousWeek' : 'schedule.previousMonth')"
                    @click="move(-1)"
                >
                    <i class="bi-chevron-left" aria-hidden="true" />
                </button>
                <button
                    class="btn btn-sm join-item"
                    :title="t(view === 'week' ? 'schedule.nextWeek' : 'schedule.nextMonth')"
                    :aria-label="t(view === 'week' ? 'schedule.nextWeek' : 'schedule.nextMonth')"
                    @click="move(1)"
                >
                    <i class="bi-chevron-right" aria-hidden="true" />
                </button>
            </div>
            <h2 class="min-w-40 text-base font-semibold first-letter:uppercase">{{ title }}</h2>
            <span v-if="loading" class="loading loading-spinner loading-xs" aria-hidden="true" />
            <span class="flex-1" />
            <span class="hidden items-center gap-1 text-xs text-base-content/70 md:inline-flex">
                {{ t('schedule.timesIn') }}
                <ChannelZone :zone="configStore.channelTimezone" time />
            </span>
            <div class="join">
                <button
                    v-for="option in ['week', 'month'] as const"
                    :key="option"
                    class="btn btn-sm join-item"
                    :class="view === option ? 'choice-on' : 'choice-off'"
                    :aria-pressed="view === option"
                    @click="view = option"
                >
                    {{ t(`schedule.view_${option}`) }}
                </button>
            </div>
            <button class="btn btn-sm btn-primary" :disabled="library.schedulable.length === 0" @click="addNow">
                <i class="bi-calendar-plus" aria-hidden="true" />
                {{ t('schedule.add') }}
            </button>
        </div>

        <p v-if="!library.isLoading && library.schedulable.length === 0" class="alert text-sm">
            <i class="bi-info-circle" aria-hidden="true" />
            {{ t(library.playlists.length === 0 ? 'schedule.noPlaylists' : 'schedule.noSchedulable') }}
        </p>

        <!-- Week: one column per day, what is on air from top to bottom. -->
        <div
            v-if="view === 'week'"
            class="overflow-hidden rounded-md border border-base-content/20 bg-base-100 shadow-sm"
        >
            <div class="grid grid-cols-[3rem_repeat(7,minmax(0,1fr))] border-b border-base-content/20 bg-base-200">
                <div />
                <div
                    v-for="day in days"
                    :key="day"
                    class="border-l border-base-content/10 px-1 py-1.5 text-center text-xs leading-tight"
                    :class="day === today ? 'font-bold' : 'text-base-content/80'"
                >
                    <div class="capitalize">{{ formatWall(`${day}T12:00:00`, locale, { weekday: 'short' }) }}</div>
                    <div class="text-sm">
                        <span :class="{ 'rounded-full bg-error px-2 py-0.5 text-white': day === today }">
                            {{ formatWall(`${day}T12:00:00`, locale, { day: '2-digit', month: '2-digit' }) }}
                        </span>
                    </div>
                </div>
            </div>
            <div ref="gridBody" class="h-[26rem] overflow-y-auto xl:h-[max(26rem,calc(100vh-700px))]">
                <div class="grid grid-cols-[3rem_repeat(7,minmax(0,1fr))]" :style="{ height: `${HOUR_PX * 24}px` }">
                    <div class="relative">
                        <span
                            v-for="hour in HOURS"
                            :key="hour"
                            class="absolute right-1.5 -translate-y-1/2 text-[11px] text-base-content/60"
                            :class="{ hidden: hour === 0 }"
                            :style="{ top: `${hour * HOUR_PX}px` }"
                        >
                            {{ String(hour).padStart(2, '0') }}:00
                        </span>
                    </div>
                    <div
                        v-for="day in days"
                        :key="day"
                        class="hour-lines relative border-l border-base-content/10"
                        :style="{ '--hour': `${HOUR_PX}px` }"
                    >
                        <button
                            v-for="block in dayBlocks(segments, day)"
                            :key="`${block.segment.start}-${block.segment.kind}`"
                            type="button"
                            class="absolute inset-x-0 overflow-clip px-1 text-left text-[11px] leading-tight transition-[filter] hover:brightness-110 focus-visible:z-10 focus-visible:outline-2"
                            :class="{
                                'mx-0.5 cursor-pointer shadow-sm': block.segment.kind === 'schedule',
                                'rounded-t': block.segment.kind === 'schedule' && block.startsHere,
                                'rounded-b': block.segment.kind === 'schedule' && block.endsHere,
                                'cursor-copy': block.segment.kind !== 'schedule',
                                'filler-pattern': block.segment.kind === 'filler',
                            }"
                            :style="blockStyle(block)"
                            :title="blockLabel(block)"
                            :aria-label="blockLabel(block)"
                            @click="clickBlock($event, block, day)"
                        >
                            <span v-if="block.segment.kind === 'schedule'" class="sticky top-0 block">
                                <span class="block truncate pt-0.5 font-semibold">
                                    {{ playlistOf(block.segment)?.name }}
                                </span>
                                <span v-if="block.height > 0.03" class="block truncate opacity-85">
                                    {{ blockRange(block) }}
                                </span>
                            </span>
                            <span
                                v-else-if="block.height > 0.08"
                                class="sticky top-0 block truncate pt-0.5 text-base-content/50"
                            >
                                {{ playlistOf(block.segment)?.name ?? t('schedule.filler') }}
                            </span>
                        </button>
                        <div
                            v-if="day === today"
                            class="pointer-events-none absolute inset-x-0 z-10 border-t-2 border-error"
                            :style="{ top: `${nowFraction * 100}%` }"
                            aria-hidden="true"
                        >
                            <span class="absolute -left-1 -top-[5px] size-2 rounded-full bg-error" />
                        </div>
                    </div>
                </div>
            </div>
        </div>

        <!-- Month: which playlists are scheduled on which day. -->
        <div v-else class="overflow-hidden rounded-md border border-base-content/20 bg-base-100 shadow-sm">
            <div class="grid grid-cols-7 border-b border-base-content/20 bg-base-200">
                <div
                    v-for="day in days.slice(0, 7)"
                    :key="day"
                    class="px-1 py-1.5 text-center text-xs capitalize text-base-content/80"
                >
                    {{ formatWall(`${day}T12:00:00`, locale, { weekday: 'short' }) }}
                </div>
            </div>
            <div class="grid grid-cols-7">
                <div
                    v-for="day in days"
                    :key="day"
                    class="flex min-h-24 flex-col gap-0.5 border-b border-l border-base-content/10 p-1 first:border-l-0"
                    :class="{ 'bg-base-200/60 text-base-content/50': day.slice(0, 7) !== anchor.slice(0, 7) }"
                >
                    <button
                        type="button"
                        class="self-start rounded-full px-1.5 text-xs hover:bg-base-300"
                        :class="{ 'bg-error font-bold text-white': day === today }"
                        :title="t('schedule.showWeek')"
                        @click="showWeekOf(day)"
                    >
                        {{ Number(day.slice(8)) }}
                    </button>
                    <button
                        v-for="segment in dayEntries(segments, day).slice(0, 3)"
                        :key="`${segment.entry_id}-${segment.start}`"
                        type="button"
                        class="truncate rounded px-1 text-left text-[11px] leading-5 hover:brightness-110"
                        :style="{
                            backgroundColor: playlistOf(segment)?.color,
                            color: textOn(playlistOf(segment)?.color),
                        }"
                        :title="`${playlistOf(segment)?.name} · ${formatWallRange(segment.start, segment.end, locale)}`"
                        @click="entryOf(segment) && emit('edit', entryOf(segment)!)"
                    >
                        <span v-if="segment.start.startsWith(day)">{{ time(segment.start) }}</span>
                        {{ playlistOf(segment)?.name }}
                    </button>
                    <button
                        v-if="dayEntries(segments, day).length > 3"
                        type="button"
                        class="text-left text-[11px] text-base-content/60 hover:underline"
                        @click="showWeekOf(day)"
                    >
                        +{{ dayEntries(segments, day).length - 3 }}
                    </button>
                    <button
                        type="button"
                        class="mt-auto self-end rounded px-1 text-xs text-base-content/40 hover:bg-base-300 hover:text-base-content"
                        :title="t('schedule.addOnDay')"
                        :aria-label="t('schedule.addOnDay')"
                        :disabled="library.schedulable.length === 0"
                        @click="newEntry(`${day}T12:00:00`)"
                    >
                        <i class="bi-plus-lg" aria-hidden="true" />
                    </button>
                </div>
            </div>
        </div>

        <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-base-content/70">
            <span class="flex items-center gap-1.5">
                <span class="size-3 rounded-sm" :style="{ backgroundColor: legendColor }" aria-hidden="true" />
                {{ t('schedule.legendSchedule') }}
            </span>
            <span class="flex items-center gap-1.5">
                <span
                    class="size-3 rounded-sm border border-base-content/30"
                    :style="{ backgroundColor: `color-mix(in srgb, ${legendColor} 14%, transparent)` }"
                    aria-hidden="true"
                />
                {{ t('schedule.legendDefault') }}
            </span>
            <span class="flex items-center gap-1.5">
                <span class="filler-pattern size-3 rounded-sm border border-base-content/30" aria-hidden="true" />
                {{ t('schedule.legendFiller') }}
            </span>
            <span v-if="view === 'week'">{{ t('schedule.clickHint') }}</span>
        </div>

        <!-- Every entry of the calendar, also the ones outside the days in view. -->
        <div class="rounded-md border border-base-content/20 bg-base-100 shadow-sm">
            <div class="flex items-center gap-2 border-b border-base-content/20 px-4 py-2">
                <h3 class="flex-1 font-semibold">{{ t('schedule.entries') }}</h3>
                <label v-if="pastCount > 0" class="flex cursor-pointer items-center gap-2 text-xs">
                    <input v-model="showPast" type="checkbox" class="toggle toggle-xs" />
                    {{ t('schedule.showPast', { count: pastCount }) }}
                </label>
            </div>
            <p v-if="visibleRows.length === 0" class="px-4 py-6 text-center text-sm text-base-content/60">
                {{ t('schedule.empty') }}
            </p>
            <ul v-else class="divide-y divide-base-content/10">
                <li
                    v-for="row in visibleRows"
                    :key="row.entry.id"
                    class="flex cursor-pointer flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2 text-sm hover:bg-base-200"
                    :class="{ 'opacity-55': row.state === 'past' }"
                    @click="emit('edit', row.entry)"
                >
                    <span
                        class="size-3 shrink-0 rounded-full"
                        :style="{ backgroundColor: row.playlist?.color }"
                        aria-hidden="true"
                    />
                    <span class="min-w-32 flex-1 truncate font-semibold">{{ row.playlist?.name }}</span>
                    <span class="flex-[2] whitespace-nowrap">
                        {{ formatWallRange(row.entry.start_at, row.entry.end_at, locale) }}
                        <span class="text-xs text-base-content/60">
                            ({{ formatLength(wall(row.entry.end_at).diff(wall(row.entry.start_at), 'second')) }})
                        </span>
                    </span>
                    <span class="flex-1 text-xs text-base-content/70">
                        <i
                            :class="row.entry.weekdays.length > 0 ? 'bi-arrow-repeat' : 'bi-1-circle'"
                            aria-hidden="true"
                        />
                        {{ repeatText(row.entry) }}
                    </span>
                    <span
                        class="text-xs text-base-content/70"
                        :title="t(row.entry.hard_cut ? 'schedule.cutHardHelp' : 'schedule.cutSoftHelp')"
                    >
                        <i :class="row.entry.hard_cut ? 'bi-scissors' : 'bi-hourglass-split'" aria-hidden="true" />
                        {{ t(row.entry.hard_cut ? 'schedule.cutHardShort' : 'schedule.cutSoftShort') }}
                    </span>
                    <span
                        v-if="onAir?.entry_id === row.entry.id"
                        class="badge badge-error badge-sm font-bold text-white"
                    >
                        {{ t('schedule.onAir') }}
                    </span>
                    <span v-else-if="row.state === 'past'" class="badge badge-ghost badge-sm">
                        {{ t('schedule.statePast') }}
                    </span>
                    <span v-else-if="row.state === 'current'" class="badge badge-success badge-sm">
                        {{ t('schedule.stateCurrent') }}
                    </span>
                    <span v-else class="badge badge-info badge-sm">{{ t('schedule.stateUpcoming') }}</span>
                    <span class="join">
                        <button
                            class="btn btn-xs join-item"
                            :title="t('schedule.edit')"
                            :aria-label="t('schedule.edit')"
                            @click.stop="emit('edit', row.entry)"
                        >
                            <i class="bi-pencil-square" aria-hidden="true" />
                        </button>
                        <button
                            class="btn btn-xs join-item hover:btn-error"
                            :title="t('schedule.delete')"
                            :aria-label="t('schedule.delete')"
                            @click.stop="deleting = row.entry"
                        >
                            <i class="bi-trash" aria-hidden="true" />
                        </button>
                    </span>
                </li>
            </ul>
        </div>

        <!-- Choices for a click on the default playlist in the week view. -->
        <div v-if="blockMenu" class="fixed inset-0 z-40" @click="blockMenu = null" @keydown.esc="blockMenu = null">
            <ul
                role="menu"
                class="menu menu-sm fixed w-60 rounded-box border border-base-content/20 bg-base-100 p-1 shadow-xl"
                :style="{
                    left: `min(${blockMenu.x}px, calc(100vw - 16rem))`,
                    top: `min(${blockMenu.y}px, calc(100vh - 6rem))`,
                }"
                @click.stop
            >
                <li role="none">
                    <button type="button" role="menuitem" @click="pickFromBlock('open')">
                        <i class="bi-collection-play" aria-hidden="true" />
                        {{ t('schedule.openDefault') }}
                    </button>
                </li>
                <li role="none">
                    <button
                        type="button"
                        role="menuitem"
                        :disabled="library.schedulable.length === 0"
                        @click="pickFromBlock('schedule')"
                    >
                        <i class="bi-calendar-plus" aria-hidden="true" />
                        {{ t('schedule.scheduleHere', { time: time(blockMenu.start) }) }}
                    </button>
                </li>
            </ul>
        </div>

        <GenericModal
            :show="Boolean(deleting)"
            :title="t('schedule.delete')"
            :text="t('schedule.deleteQuestion')"
            :confirm-label="t('schedule.deleteConfirmButton')"
            variant="danger"
            :modal-action="removeEntry"
        />
    </section>
</template>
<style scoped>
.hour-lines {
    background-image: linear-gradient(
        to bottom,
        color-mix(in srgb, currentColor 12%, transparent) 1px,
        transparent 1px
    );
    background-size: 100% var(--hour);
}

.filler-pattern {
    background-image: repeating-linear-gradient(
        135deg,
        color-mix(in srgb, currentColor 14%, transparent) 0 6px,
        transparent 6px 12px
    );
}
</style>
