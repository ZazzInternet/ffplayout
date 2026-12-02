<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import GenericModal from '@/components/utils/GenericModal.vue'

import { channelWallClock } from '@/composables/channelTime'
import { useModalFocus } from '@/composables/useModalFocus'
import {
    DAY,
    WALL_CLOCK,
    endOfDay,
    entryProblem,
    firstOccurrence,
    formatLength,
    formatWall,
    formatWallRange,
    wall,
    weekdayName,
} from '@/composables/scheduleCalendar'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useLibrary, type ScheduleEntryDraft } from '@/stores/library'

const props = defineProps<{
    /** The entry to create or to change; `null` keeps the dialog closed. */
    entry: ScheduleEntryDraft | null
}>()

const emit = defineEmits<{ close: [] }>()

const { t, locale } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const library = useLibrary()

const INPUT = 'YYYY-MM-DDTHH:mm'
const WEEKDAYS = [1, 2, 3, 4, 5, 6, 7]

type Repeat = 'none' | 'daily' | 'weekly'

const form = ref({
    id: 0,
    playlist_id: 0,
    startNow: false,
    start: '',
    end: '',
    repeat: 'none' as Repeat,
    weekdays: [] as number[],
    repeat_until: '',
    hard_cut: true,
})
const initial = ref('')
const saving = ref(false)
const showDelete = ref(false)
/** An existing entry shows its playlist as text until it is to be changed. */
const choosingPlaylist = ref(true)

/** Playlists the entry can put on air: never the default, which plays whenever nothing is scheduled. */
const choices = computed(() => {
    const list = library.schedulable
    const current = library.byId(form.value.playlist_id)

    return current && !list.includes(current) ? [current, ...list] : list
})

watch(
    () => props.entry,
    (entry) => {
        if (!entry) return

        const wanted = library.byId(entry.playlist_id)
        const playlistId = wanted && !wanted.is_default ? wanted.id : (library.schedulable[0]?.id ?? 0)

        showDelete.value = false
        choosingPlaylist.value = !entry.id
        form.value = {
            id: entry.id ?? 0,
            playlist_id: playlistId,
            startNow: entry.start_now ?? false,
            start: wall(entry.start_at).format(INPUT),
            end: wall(entry.end_at).format(INPUT),
            repeat: entry.weekdays.length === 0 ? 'none' : entry.weekdays.length === 7 ? 'daily' : 'weekly',
            weekdays: [...entry.weekdays],
            repeat_until: entry.repeat_until ?? '',
            hard_cut: entry.hard_cut,
        }
        initial.value = JSON.stringify(form.value)
    },
    { immediate: true },
)

const dirty = computed(() => JSON.stringify(form.value) !== initial.value)

function now() {
    return channelWallClock(configStore.channelTimezone)
}

/** The entry as it will be stored. */
const draft = computed<ScheduleEntryDraft>(() => {
    const start = form.value.startNow ? now() : wall(form.value.start).format(WALL_CLOCK)
    const weekdays =
        form.value.repeat === 'daily' ? WEEKDAYS : form.value.repeat === 'weekly' ? [...form.value.weekdays].sort() : []

    return {
        id: form.value.id || undefined,
        playlist_id: form.value.playlist_id,
        start_at: start,
        end_at: wall(form.value.end).format(WALL_CLOCK),
        weekdays,
        repeat_until: weekdays.length > 0 && form.value.repeat_until ? form.value.repeat_until : null,
        hard_cut: form.value.hard_cut,
    }
})

const problem = computed(() => {
    if (form.value.repeat === 'weekly' && form.value.weekdays.length === 0) return 'schedule.errorWeekdays'
    if (draft.value.weekdays.length > 0 && !first.value) return 'schedule.errorNoOccurrence'

    return entryProblem(draft.value)
})

const playlist = computed(() => library.byId(form.value.playlist_id))
const length = computed(() => wall(draft.value.end_at).diff(wall(draft.value.start_at), 'second'))
/** When the entry first goes on air; for weekdays not always its start date. */
const first = computed(() => firstOccurrence(draft.value))
const firstEnd = computed(() =>
    first.value ? wall(first.value).add(length.value, 'second').format(WALL_CLOCK) : draft.value.end_at,
)

/** A playlist that plays once and is shorter than its time hands over early. */
const endsEarly = computed(
    () => playlist.value && !playlist.value.looped && playlist.value.length > 0 && playlist.value.length < length.value,
)

/** A plain sentence that says what the entry does. */
const summary = computed(() => {
    if (problem.value || !playlist.value || !first.value) return ''

    const range = formatWallRange(first.value, firstEnd.value, locale.value)
    const days = draft.value.weekdays

    if (days.length === 0) return t('schedule.summaryOnce', { name: playlist.value.name, range })

    const names =
        days.length === 7 ? t('schedule.everyDay') : days.map((day) => weekdayName(day, locale.value)).join(', ')
    const until = draft.value.repeat_until
        ? t('schedule.summaryUntil', {
              date: formatWall(`${draft.value.repeat_until}T12:00:00`, locale.value, { dateStyle: 'short' }),
          })
        : t('schedule.summaryForever')

    return t('schedule.summaryRepeat', { name: playlist.value.name, range, days: names, until })
})

/** What the calendar puts on air when this entry hands over, the first time. */
const followUp = ref('')
let followRequest = 0

watch(
    () => [problem.value, first.value, firstEnd.value, endsEarly.value, playlist.value?.length],
    async () => {
        const channel = configStore.channels[configStore.i]?.id
        const current = ++followRequest

        followUp.value = ''

        if (problem.value || !first.value || !channel || !playlist.value) return

        const handOver = endsEarly.value
            ? wall(first.value).add(Math.round(playlist.value.length), 'second').format(WALL_CLOCK)
            : firstEnd.value

        try {
            const timeline = await library.timeline(
                channel,
                handOver,
                wall(handOver).add(1, 'minute').format(WALL_CLOCK),
            )
            const next = timeline.segments[0]

            if (current !== followRequest || !next || (form.value.id && next.entry_id === form.value.id)) return

            const name = library.byId(next.playlist_id)?.name ?? ''

            followUp.value =
                next.kind === 'schedule'
                    ? t('schedule.followEntry', { name })
                    : next.kind === 'default'
                      ? t('schedule.followDefault', { name })
                      : t('schedule.followFiller')
        } catch {
            // The sentence is a help; the entry can be saved without it.
        }
    },
    { immediate: true },
)

function setStartMode(startNow: boolean) {
    form.value.startNow = startNow

    if (!startNow && !form.value.start) form.value.start = wall(now()).format(INPUT)
}

function startTime() {
    return wall(form.value.startNow ? now() : form.value.start)
}

function endAfter(hours: number) {
    form.value.end = startTime().add(hours, 'hour').format(INPUT)
}

function endAtMidnight() {
    form.value.end = wall(endOfDay(startTime().format(WALL_CLOCK))).format(INPUT)
}

function toggleWeekday(day: number) {
    const days = form.value.weekdays

    form.value.weekdays = days.includes(day) ? days.filter((item) => item !== day) : [...days, day]
}

function setRepeat(repeat: Repeat) {
    form.value.repeat = repeat

    // Start with the weekday the entry begins on.
    if (repeat === 'weekly' && form.value.weekdays.length === 0) {
        form.value.weekdays = [startTime().day() || 7]
    }
}

/** Closing keeps nothing that was typed; ask when something was. */
function requestClose() {
    if (dirty.value && !window.confirm(t('schedule.discardQuestion'))) return

    emit('close')
}

const dialog = ref<HTMLElement>()

useModalFocus(() => Boolean(props.entry), dialog, requestClose)

async function save() {
    const channel = configStore.channels[configStore.i]?.id

    if (!channel || problem.value || saving.value) return

    saving.value = true

    try {
        await library.saveEntry(channel, draft.value)
        indexStore.msgAlert('success', t('schedule.saved'), 2)
        emit('close')
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    } finally {
        saving.value = false
    }
}

async function remove(confirmed: boolean) {
    const channel = configStore.channels[configStore.i]?.id

    showDelete.value = false

    if (!confirmed || !channel || !form.value.id) return

    try {
        await library.removeEntry(channel, form.value.id)
        indexStore.msgAlert('success', t('schedule.deleted'), 2)
        emit('close')
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

const minRepeatUntil = computed(() => startTime().format(DAY))
</script>
<template>
    <div
        v-if="entry"
        class="fixed inset-0 z-50 flex justify-center overflow-auto bg-black/30 py-5"
        role="dialog"
        aria-modal="true"
        :aria-label="t(form.id ? 'schedule.edit' : 'schedule.add')"
    >
        <form
            ref="dialog"
            tabindex="-1"
            class="my-auto flex w-[min(34rem,92vw)] flex-col gap-4 rounded-md bg-base-100 p-5 shadow-xl outline-none"
            @submit.prevent="save"
        >
            <div class="flex items-center gap-2">
                <h2 class="flex-1 truncate text-lg font-bold">{{ t(form.id ? 'schedule.edit' : 'schedule.add') }}</h2>
                <button
                    type="button"
                    class="btn btn-sm btn-circle btn-ghost"
                    :title="t('close')"
                    :aria-label="t('close')"
                    @click="requestClose"
                >
                    <i class="bi-x-lg" aria-hidden="true" />
                </button>
            </div>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('schedule.playlist') }}</legend>
                <p v-if="choices.length === 0" class="text-sm text-warning">
                    <i class="bi-info-circle" aria-hidden="true" />
                    {{ t('schedule.noSchedulable') }}
                </p>
                <div v-else-if="!choosingPlaylist" class="flex items-center gap-2">
                    <span
                        class="size-4 shrink-0 rounded-full"
                        :style="{ backgroundColor: playlist?.color }"
                        aria-hidden="true"
                    />
                    <span class="truncate font-semibold">{{ playlist?.name }}</span>
                    <span class="text-xs text-base-content/60">
                        {{ formatLength(playlist?.length ?? 0) }} ·
                        {{ t(playlist?.looped ? 'library.looped' : 'library.once') }}
                    </span>
                    <button type="button" class="btn btn-ghost btn-xs ms-auto" @click="choosingPlaylist = true">
                        <i class="bi-arrow-left-right" aria-hidden="true" />
                        {{ t('schedule.changePlaylist') }}
                    </button>
                </div>
                <div v-else class="flex items-center gap-2">
                    <span
                        class="size-4 shrink-0 rounded-full border border-base-content/20"
                        :style="{ backgroundColor: playlist?.color ?? 'transparent' }"
                        aria-hidden="true"
                    />
                    <select v-model.number="form.playlist_id" class="select select-sm w-full" required>
                        <option v-for="item in choices" :key="item.id" :value="item.id">
                            {{ item.name }} · {{ formatLength(item.length) }} ·
                            {{ t(item.looped ? 'library.looped' : 'library.once') }}
                        </option>
                    </select>
                </div>
            </fieldset>

            <div class="grid gap-4 sm:grid-cols-2">
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('schedule.start') }}</legend>
                    <div class="join mb-1 w-full">
                        <button
                            type="button"
                            class="btn btn-xs join-item flex-1"
                            :class="form.startNow ? 'choice-on' : 'choice-off'"
                            :aria-pressed="form.startNow"
                            @click="setStartMode(true)"
                        >
                            <i class="bi-lightning-charge-fill" aria-hidden="true" />
                            {{ t('schedule.now') }}
                        </button>
                        <button
                            type="button"
                            class="btn btn-xs join-item flex-1"
                            :class="!form.startNow ? 'choice-on' : 'choice-off'"
                            :aria-pressed="!form.startNow"
                            @click="setStartMode(false)"
                        >
                            <i class="bi-calendar-event" aria-hidden="true" />
                            {{ t('schedule.atTime') }}
                        </button>
                    </div>
                    <input
                        v-if="!form.startNow"
                        v-model="form.start"
                        type="datetime-local"
                        class="input input-sm w-full"
                        required
                        :aria-label="t('schedule.start')"
                    />
                    <p v-else class="text-xs text-base-content/70">{{ t('schedule.nowHelp') }}</p>
                </fieldset>

                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('schedule.end') }}</legend>
                    <div class="join mb-1 w-full">
                        <button
                            type="button"
                            class="btn btn-xs btn-outline border-base-content/30 join-item flex-1"
                            @click="endAfter(1)"
                        >
                            {{ t('schedule.plusHours', { hours: 1 }) }}
                        </button>
                        <button
                            type="button"
                            class="btn btn-xs btn-outline border-base-content/30 join-item flex-1"
                            @click="endAfter(3)"
                        >
                            {{ t('schedule.plusHours', { hours: 3 }) }}
                        </button>
                        <button
                            type="button"
                            class="btn btn-xs btn-outline border-base-content/30 join-item flex-1"
                            @click="endAtMidnight"
                        >
                            {{ t('schedule.midnight') }}
                        </button>
                    </div>
                    <input
                        v-model="form.end"
                        type="datetime-local"
                        class="input input-sm w-full"
                        required
                        :aria-label="t('schedule.end')"
                    />
                </fieldset>
            </div>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('schedule.repeat') }}</legend>
                <div class="join w-full">
                    <button
                        v-for="option in ['none', 'daily', 'weekly'] as const"
                        :key="option"
                        type="button"
                        class="btn btn-sm join-item flex-1"
                        :class="form.repeat === option ? 'choice-on' : 'choice-off'"
                        :aria-pressed="form.repeat === option"
                        @click="setRepeat(option)"
                    >
                        {{ t(`schedule.repeat_${option}`) }}
                    </button>
                </div>
                <div v-if="form.repeat === 'weekly'" class="mt-2 flex flex-wrap gap-1">
                    <button
                        v-for="day in WEEKDAYS"
                        :key="day"
                        type="button"
                        class="btn btn-sm min-w-12 flex-1 capitalize"
                        :class="form.weekdays.includes(day) ? 'choice-on' : 'choice-off'"
                        :aria-pressed="form.weekdays.includes(day)"
                        @click="toggleWeekday(day)"
                    >
                        {{ weekdayName(day, locale) }}
                    </button>
                </div>
                <template v-if="form.repeat !== 'none'">
                    <p class="mt-1 text-xs text-base-content/70">{{ t('schedule.repeatStartHelp') }}</p>
                    <label class="mt-2 flex flex-wrap items-center gap-2 text-sm">
                        {{ t('schedule.repeatUntil') }}
                        <input
                            v-model="form.repeat_until"
                            type="date"
                            class="input input-sm w-44"
                            :min="minRepeatUntil"
                        />
                        <span class="text-xs text-base-content/60">{{ t('schedule.repeatUntilHelp') }}</span>
                    </label>
                </template>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('schedule.cut') }}</legend>
                <label class="flex cursor-pointer items-start gap-3 rounded-md p-2 hover:bg-base-200">
                    <input v-model="form.hard_cut" type="radio" class="radio radio-sm mt-0.5" :value="true" />
                    <span>
                        <span class="block text-sm font-semibold">{{ t('schedule.cutHard') }}</span>
                        <span class="block text-xs text-base-content/70">{{ t('schedule.cutHardHelp') }}</span>
                    </span>
                </label>
                <label class="flex cursor-pointer items-start gap-3 rounded-md p-2 hover:bg-base-200">
                    <input v-model="form.hard_cut" type="radio" class="radio radio-sm mt-0.5" :value="false" />
                    <span>
                        <span class="block text-sm font-semibold">{{ t('schedule.cutSoft') }}</span>
                        <span class="block text-xs text-base-content/70">{{ t('schedule.cutSoftHelp') }}</span>
                    </span>
                </label>
                <p v-if="endsEarly" class="px-2 text-xs text-base-content/70">
                    <i class="bi-info-circle" aria-hidden="true" />
                    {{ t('schedule.cutEndsEarly') }}
                </p>
            </fieldset>

            <div
                class="rounded-md border p-3 text-sm"
                :class="problem ? 'border-warning/60 bg-warning/10' : 'border-base-content/20 bg-base-200'"
                role="status"
            >
                <template v-if="problem">
                    <i class="bi-exclamation-triangle-fill text-warning" aria-hidden="true" />
                    {{ t(problem) }}
                </template>
                <template v-else>
                    <p>{{ summary }}</p>
                    <p v-if="endsEarly" class="mt-1 text-xs text-base-content/70">
                        {{ t('schedule.endsEarly', { length: formatLength(playlist?.length ?? 0) }) }}
                    </p>
                    <p v-if="followUp" class="mt-1 text-xs text-base-content/70">{{ followUp }}</p>
                    <p class="mt-1 text-xs text-base-content/70">{{ t('schedule.overlapHelp') }}</p>
                </template>
            </div>

            <div class="flex items-center gap-2">
                <button v-if="form.id" type="button" class="btn btn-sm btn-ghost text-error" @click="showDelete = true">
                    <i class="bi-trash" aria-hidden="true" />
                    {{ t('schedule.delete') }}
                </button>
                <span class="flex-1" />
                <button type="button" class="btn btn-sm btn-ghost" @click="requestClose">{{ t('cancel') }}</button>
                <button type="submit" class="btn btn-sm btn-primary" :disabled="Boolean(problem) || saving">
                    <span v-if="saving" class="loading loading-spinner loading-xs" aria-hidden="true" />
                    {{ t('schedule.save') }}
                </button>
            </div>
        </form>

        <GenericModal
            :show="showDelete"
            :title="t('schedule.delete')"
            :text="t('schedule.deleteQuestion')"
            :confirm-label="t('schedule.deleteConfirmButton')"
            variant="danger"
            :modal-action="remove"
        />
    </div>
</template>
