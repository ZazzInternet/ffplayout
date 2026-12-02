<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import Multiselect from '@vueform/multiselect'

import GenericModal from '@/components/utils/GenericModal.vue'

import { authFetch } from '@/composables/authFetch'
import { useVariables } from '@/composables/variables'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'

const { t } = useI18n()
const { multiSelectClasses } = useVariables()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()

const ROLES: Record<number, string> = { 1: 'global_admin', 2: 'channel_admin', 3: 'user' }
const ROLE_CHOICES = [3, 2, 1] as const

/**
 * Codes for two-factor login go out by mail; without a complete mail server
 * the option has no effect, so it is shown off with the reason.
 */
const mailReady = ref(true)

const users = ref<User[]>([])
const selected = ref<User>()
const loading = ref(true)
const saving = ref(false)

const newPass = ref('')
const confirmPass = ref('')
const currentPass = ref('')

const showAddModal = ref(false)
const showDeleteModal = ref(false)

const isSelf = computed(() => selected.value?.id === configStore.currentUser)
const mismatch = computed(() => confirmPass.value !== '' && newPass.value !== confirmPass.value)

function emptyUser(): User {
    return {
        id: 0,
        username: '',
        mail: '',
        password: '',
        confirm: '',
        admin: false,
        channel_ids: [configStore.channels[configStore.i]?.id ?? 1],
        role_id: 3,
        two_factor: true,
    }
}

const newUser = ref(emptyUser())

onMounted(async () => {
    authFetch<GlobalSettings>('/api/global', { headers: authStore.authHeader })
        .then((settings) => {
            mailReady.value = Boolean(settings.smtp_server && settings.smtp_user && settings.smtp_password_set)
        })
        .catch(() => undefined)
    await loadUsers()
    await select(configStore.currentUser)
})

async function loadUsers() {
    try {
        users.value = await authFetch<User[]>('/api/users', { headers: authStore.authHeader })
    } catch (e) {
        indexStore.msgAlert('error', e instanceof Error ? e.message : String(e), 3)
    } finally {
        loading.value = false
    }
}

async function select(id: number) {
    newPass.value = ''
    confirmPass.value = ''
    currentPass.value = ''

    try {
        // The list only carries the names; the details are read per user.
        selected.value = await authFetch<User>(`/api/user/${id}`, { headers: authStore.authHeader })
    } catch (e) {
        indexStore.msgAlert('error', e instanceof Error ? e.message : String(e), 3)
    }
}

async function save() {
    const user = selected.value

    if (!user) return

    if (newPass.value !== confirmPass.value) {
        indexStore.msgAlert('error', t('user.mismatch'), 3)
        return
    }

    const ownPasswordChanged = newPass.value !== '' && isSelf.value
    saving.value = true

    await authStore.inspectToken()

    try {
        // The server asks for the current password before it changes the
        // password or the mail address of the own account.
        await configStore.setUserConfig({
            ...user,
            ...(newPass.value ? { password: newPass.value } : {}),
            current_password: currentPass.value,
        })
        indexStore.msgAlert('success', t('user.updateSuccess'), 2)

        if (ownPasswordChanged) {
            // The server ended all sessions of this account; log in again.
            await configStore.logout()
            return
        }

        if (isSelf.value) await configStore.getUserConfig()

        await select(user.id)
    } catch (e) {
        indexStore.msgAlert('error', `${t('user.updateFailed')} ${e instanceof Error ? e.message : ''}`, 4)
    } finally {
        saving.value = false
    }
}

async function addUser(confirmed: boolean) {
    if (!confirmed) {
        showAddModal.value = false
        newUser.value = emptyUser()
        return
    }

    const user = newUser.value

    if (!user.username || !user.password || user.password !== user.confirm) {
        indexStore.msgAlert('error', t('user.mismatch'), 3)
        return
    }

    delete user.admin

    await authStore.inspectToken()

    try {
        const username = user.username

        await configStore.addNewUser(user)
        showAddModal.value = false
        indexStore.msgAlert('success', t('user.addSuccess'), 2)

        await loadUsers()

        const created = users.value.find((item) => item.username === username)

        if (created) await select(created.id)
    } catch (e) {
        indexStore.msgAlert('error', `${t('user.addFailed')} ${e instanceof Error ? e.message : ''}`, 4)
    }

    newUser.value = emptyUser()
}

async function deleteUser(confirmed: boolean) {
    showDeleteModal.value = false

    const user = selected.value

    if (!confirmed || !user || isSelf.value) return

    try {
        await authFetch(`/api/user/${user.id}`, { method: 'DELETE', headers: authStore.authHeader })
        indexStore.msgAlert('success', t('user.deleteSuccess'), 2)

        await loadUsers()
        await select(configStore.currentUser)
    } catch (e) {
        indexStore.msgAlert('error', `${t('user.deleteError')}: ${e}`, 3)
    }
}
</script>
<template>
    <div class="w-full max-w-300">
        <div class="flex flex-wrap items-start gap-3">
            <div class="grow">
                <h1 class="page-title">{{ t('settings.users') }}</h1>
                <p class="page-lead">{{ t('settings.usersHelp') }}</p>
            </div>
            <button type="button" class="btn btn-accent" @click="showAddModal = true">
                <i class="bi-plus-lg" aria-hidden="true" />
                {{ t('user.add') }}
            </button>
        </div>

        <div class="grid gap-4 mt-6 md:grid-cols-[16rem_minmax(0,1fr)]">
            <div class="data-card p-1 self-start" :aria-busy="loading">
                <ul>
                    <li v-for="item in users" :key="item.id">
                        <button
                            type="button"
                            class="user-row"
                            :class="{ 'is-current': item.id === selected?.id }"
                            :aria-current="item.id === selected?.id ? 'true' : undefined"
                            @click="select(item.id)"
                        >
                            <span class="user-avatar" aria-hidden="true">
                                {{ item.username.charAt(0).toUpperCase() }}
                            </span>
                            <span class="truncate grow text-left">{{ item.username }}</span>
                            <span v-if="item.id === configStore.currentUser" class="badge badge-sm badge-ghost">
                                {{ t('settings.you') }}
                            </span>
                        </button>
                    </li>
                </ul>
            </div>

            <form v-if="selected" class="data-card p-4 lg:p-6 flex flex-col gap-1" @submit.prevent="save">
                <div class="flex flex-wrap items-center gap-2">
                    <h2 class="text-lg font-semibold grow truncate">{{ selected.username }}</h2>
                    <span class="badge badge-ghost">{{ t(`roles.${ROLES[selected.role_id ?? 3] ?? 'user'}`) }}</span>
                </div>

                <fieldset class="fieldset" :disabled="isSelf">
                    <legend class="fieldset-legend">{{ t('user.role') }}</legend>
                    <div class="join" role="radiogroup" :aria-label="t('user.role')">
                        <label
                            v-for="role in ROLE_CHOICES"
                            :key="role"
                            class="btn btn-sm join-item"
                            :class="selected.role_id === role ? 'choice-on' : 'choice-off'"
                        >
                            <input v-model="selected.role_id" type="radio" class="sr-only" :value="role" />
                            {{ t(`roles.${ROLES[role]}`) }}
                        </label>
                    </div>
                    <p class="label whitespace-normal">
                        {{ isSelf ? t('user.roleOwn') : t(`user.roleHelp_${ROLES[selected.role_id ?? 3]}`) }}
                    </p>
                </fieldset>

                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('user.mail') }}</legend>
                    <input v-model="selected.mail" type="email" name="mail" class="input w-full max-w-md" />
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('user.newPass') }}</legend>
                    <input
                        v-model="newPass"
                        type="password"
                        name="new-password"
                        autocomplete="new-password"
                        class="input w-full max-w-md"
                    />
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('user.confirmPass') }}</legend>
                    <input
                        v-model="confirmPass"
                        type="password"
                        name="confirm-password"
                        autocomplete="new-password"
                        class="input w-full max-w-md"
                        :class="{ 'input-error': mismatch }"
                        :aria-invalid="mismatch"
                    />
                    <p v-if="mismatch" class="label text-error" role="alert">{{ t('user.mismatch') }}</p>
                </fieldset>
                <fieldset v-if="isSelf" class="fieldset">
                    <legend class="fieldset-legend">{{ t('user.currentPass') }}</legend>
                    <input
                        v-model="currentPass"
                        type="password"
                        name="current-password"
                        autocomplete="current-password"
                        class="input w-full max-w-md"
                    />
                    <p class="label whitespace-normal">{{ t('user.currentPassHelp') }}</p>
                </fieldset>

                <fieldset class="fieldset mt-2" :disabled="!mailReady">
                    <label class="fieldset-label text-base-content">
                        <input
                            :checked="mailReady && selected.two_factor"
                            type="checkbox"
                            class="checkbox"
                            @change="selected.two_factor = ($event.target as HTMLInputElement).checked"
                        />
                        {{ t('user.twoFactor') }}
                    </label>
                </fieldset>
                <p v-if="!mailReady" class="text-xs text-base-content/70">
                    <i class="bi-info-circle" aria-hidden="true" />
                    {{ t('user.twoFactorNeedsMail') }}
                    <RouterLink :to="{ name: 'settings-notifications' }" class="link">{{
                        t('user.twoFactorMailLink')
                    }}</RouterLink>
                </p>

                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('nav.channels') }}</legend>
                    <div class="w-full max-w-md">
                        <Multiselect
                            v-model="selected.channel_ids"
                            :options="configStore.channels"
                            mode="tags"
                            :close-on-select="true"
                            :can-clear="false"
                            label="name"
                            value-prop="id"
                            :classes="multiSelectClasses"
                            :disabled="selected.role_id === 1"
                        />
                    </div>
                    <p v-if="selected.role_id === 1" class="label whitespace-normal">
                        {{ t('settings.adminAllChannels') }}
                    </p>
                </fieldset>

                <div class="flex flex-wrap gap-2 mt-5">
                    <button class="btn btn-accent" type="submit" :disabled="mismatch || saving">
                        <span v-if="saving" class="loading loading-spinner loading-xs" />
                        {{ t('user.save') }}
                    </button>
                    <button
                        type="button"
                        class="btn btn-ghost text-error ms-auto"
                        :disabled="isSelf"
                        :title="isSelf ? t('user.deleteNotPossible') : undefined"
                        @click="showDeleteModal = true"
                    >
                        <i class="bi-trash" aria-hidden="true" />
                        {{ t('user.delete') }}
                    </button>
                </div>
            </form>
        </div>
    </div>

    <GenericModal
        :show="showDeleteModal"
        :title="t('user.delete')"
        :text="t('user.deleteQuestion', { name: selected?.username ?? '' })"
        :confirm-label="t('user.delete')"
        variant="danger"
        :modal-action="deleteUser"
    />
    <GenericModal :show="showAddModal" :title="t('user.add')" :modal-action="addUser">
        <div class="w-full sm:w-120 max-w-full min-h-110">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.name') }}</legend>
                <input v-model="newUser.username" type="text" name="username" autocomplete="off" class="input w-full" />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.mail') }}</legend>
                <input v-model="newUser.mail" type="email" name="mail" autocomplete="off" class="input w-full" />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.password') }}</legend>
                <input
                    v-model="newUser.password"
                    type="password"
                    name="new-password"
                    autocomplete="new-password"
                    class="input w-full"
                />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.confirmPass') }}</legend>
                <input
                    v-model="newUser.confirm"
                    type="password"
                    name="confirm-password"
                    autocomplete="new-password"
                    class="input w-full"
                />
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('nav.channels') }}</legend>
                <Multiselect
                    v-model="newUser.channel_ids"
                    :options="configStore.channels"
                    mode="tags"
                    :close-on-select="true"
                    :can-clear="false"
                    label="name"
                    value-prop="id"
                    :classes="multiSelectClasses"
                    :disabled="newUser.role_id === 1"
                />
                <p v-if="newUser.role_id === 1" class="label whitespace-normal">
                    {{ t('settings.adminAllChannels') }}
                </p>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.role') }}</legend>
                <div class="join" role="radiogroup" :aria-label="t('user.role')">
                    <label
                        v-for="role in ROLE_CHOICES"
                        :key="role"
                        class="btn btn-sm join-item"
                        :class="newUser.role_id === role ? 'choice-on' : 'choice-off'"
                    >
                        <input v-model="newUser.role_id" type="radio" class="sr-only" :value="role" />
                        {{ t(`roles.${ROLES[role]}`) }}
                    </label>
                </div>
                <p class="label whitespace-normal">{{ t(`user.roleHelp_${ROLES[newUser.role_id ?? 3]}`) }}</p>
            </fieldset>

            <fieldset class="fieldset mt-2" :disabled="!mailReady">
                <label class="fieldset-label text-base-content">
                    <input
                        :checked="mailReady && newUser.two_factor"
                        type="checkbox"
                        class="checkbox"
                        @change="newUser.two_factor = ($event.target as HTMLInputElement).checked"
                    />
                    {{ t('user.twoFactor') }}
                </label>
            </fieldset>
            <p v-if="!mailReady" class="text-xs text-base-content/70">{{ t('user.twoFactorNeedsMail') }}</p>
        </div>
    </GenericModal>
</template>
<style scoped>
.user-row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    width: 100%;
    min-height: 44px;
    padding: 0 0.6rem;
    border-radius: 0.5rem;
    cursor: pointer;
    transition: background-color 150ms ease;
}

.user-row:hover {
    background: color-mix(in oklab, var(--color-base-content) 8%, transparent);
}

.user-row.is-current {
    background: color-mix(in oklab, var(--color-accent) 16%, transparent);
    font-weight: 600;
}

.user-avatar {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-base-content) 12%, transparent);
    font-size: 13px;
    font-weight: 700;
}
</style>
