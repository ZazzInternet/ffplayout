<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { cloneDeep } from 'es-toolkit/object'
import { isEqual } from 'es-toolkit/predicate'
import { useI18n } from 'vue-i18n'

import { authFetch } from '@/composables/authFetch'
import { useUnsavedGuard } from '@/composables/useUnsavedGuard'
import UnsavedBar from '@/components/config/UnsavedBar.vue'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()

const settings = ref({} as GlobalSettings)
const savedSettings = ref({} as GlobalSettings)
const smtpPassword = ref('')
const notificationToken = ref('')
const clearPassword = ref(false)
const clearToken = ref(false)
const loading = ref(true)
const testing = ref(false)
const saving = ref(false)

/** Mail goes out only with a server, a user and a password. */
const mailReady = computed(() =>
    Boolean(savedSettings.value.smtp_server && savedSettings.value.smtp_user && savedSettings.value.smtp_password_set),
)
const pushReady = computed(() => Boolean(savedSettings.value.notification_server))

useUnsavedGuard(isChanged, () => t('config.leaveUnsaved'))

onMounted(getSettings)

async function getSettings() {
    loading.value = true

    try {
        settings.value = await authFetch<GlobalSettings>('/api/global', {
            headers: authStore.authHeader,
        })
        savedSettings.value = cloneDeep(settings.value)
        smtpPassword.value = ''
        notificationToken.value = ''
        clearPassword.value = false
        clearToken.value = false
    } catch {
        indexStore.msgAlert('error', t('config.updateGlobalFailed'), 3)
    } finally {
        loading.value = false
    }
}

function isChanged() {
    return (
        smtpPassword.value.length > 0 ||
        notificationToken.value.length > 0 ||
        clearPassword.value ||
        clearToken.value ||
        !isEqual(settings.value, savedSettings.value)
    )
}

async function save() {
    saving.value = true

    try {
        settings.value = await authFetch<GlobalSettings>('/api/global', {
            method: 'PUT',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({
                smtp_server: settings.value.smtp_server,
                smtp_user: settings.value.smtp_user,
                smtp_password: smtpPassword.value,
                smtp_starttls: settings.value.smtp_starttls,
                smtp_port: settings.value.smtp_port,
                notification_server: settings.value.notification_server,
                notification_token: notificationToken.value,
                clear_smtp_password: clearPassword.value,
                clear_notification_token: clearToken.value,
            }),
        })

        savedSettings.value = cloneDeep(settings.value)
        smtpPassword.value = ''
        notificationToken.value = ''
        clearPassword.value = false
        clearToken.value = false
        await configStore.getPlayoutConfig()
        indexStore.msgAlert('success', t('config.updateGlobalSuccess'), 2)
    } catch (error) {
        indexStore.msgAlert(
            'error',
            `${t('config.updateGlobalFailed')} ${error instanceof Error ? error.message : ''}`,
            4,
        )
    } finally {
        saving.value = false
    }
}

/** Sends a mail with the saved settings to the own address. */
async function testMail() {
    testing.value = true

    try {
        const recipient = await authFetch<string>('/api/global/test-mail', {
            method: 'POST',
            headers: authStore.authHeader,
        })

        indexStore.msgAlert('success', t('config.testMailSent', { recipient }), 4)
    } catch (error) {
        indexStore.msgAlert(
            'error',
            t('config.testMailFailed', { error: error instanceof Error ? error.message : String(error) }),
            6,
        )
    } finally {
        testing.value = false
    }
}
</script>

<template>
    <div v-if="authStore.role === 'global_admin'" class="w-full max-w-200">
        <h1 class="page-title">{{ t('settings.notifications') }}</h1>
        <p class="page-lead">{{ t('settings.notificationsHelp') }}</p>
        <form v-if="!loading" class="mt-5 flex flex-col gap-1" @submit.prevent="save">
            <h2 class="section-title flex items-center gap-2">
                {{ t('config.smtp') }}
                <span class="badge badge-sm" :class="mailReady ? 'badge-success' : 'badge-ghost'">
                    {{ t(mailReady ? 'config.serviceActive' : 'config.serviceOff') }}
                </span>
            </h2>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.smtpServer') }}</legend>
                <input v-model="settings.smtp_server" type="text" class="input w-full" name="smtp_server" />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.smtpUser') }}</legend>
                <input v-model="settings.smtp_user" type="text" class="input w-full" name="smtp_user" />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.smtpPassword') }}</legend>
                <div class="flex flex-wrap items-center gap-2">
                    <input
                        v-model="smtpPassword"
                        type="password"
                        autocomplete="new-password"
                        class="input grow"
                        :aria-label="t('config.smtpPassword')"
                        :disabled="clearPassword"
                        :placeholder="
                            settings.smtp_password_set ? t('config.passwordConfigured') : t('config.placeholderPass')
                        "
                    />
                    <label v-if="settings.smtp_password_set" class="fieldset-label text-base-content">
                        <input v-model="clearPassword" type="checkbox" class="checkbox checkbox-sm" />
                        {{ t('config.removePassword') }}
                    </label>
                </div>
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.smtpPort') }}</legend>
                <input v-model.number="settings.smtp_port" type="number" min="1" max="65535" class="input w-full" />
            </fieldset>
            <fieldset class="fieldset mt-2">
                <label class="fieldset-label text-base-content">
                    <input v-model="settings.smtp_starttls" type="checkbox" class="checkbox" />
                    {{ t('config.smtpStarttls') }}
                </label>
            </fieldset>
            <div class="mt-2 flex flex-wrap items-center gap-2">
                <button
                    type="button"
                    class="btn btn-sm btn-outline"
                    :disabled="!mailReady || isChanged() || testing"
                    @click="testMail"
                >
                    <span v-if="testing" class="loading loading-spinner loading-xs" aria-hidden="true" />
                    <i v-else class="bi-send" aria-hidden="true" />
                    {{ t('config.sendTestMail') }}
                </button>
                <span class="text-xs text-base-content/70">
                    {{
                        t(
                            !mailReady
                                ? 'config.testMailNeedsSettings'
                                : isChanged()
                                  ? 'config.testMailSaveFirst'
                                  : 'config.testMailHelp',
                        )
                    }}
                </span>
            </div>

            <h2 class="section-title mt-6 flex items-center gap-2">
                {{ t('config.notification') }}
                <span class="badge badge-sm" :class="pushReady ? 'badge-success' : 'badge-ghost'">
                    {{ t(pushReady ? 'config.serviceActive' : 'config.serviceOff') }}
                </span>
            </h2>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.notificationServer') }}</legend>
                <input
                    v-model="settings.notification_server"
                    type="url"
                    name="notification_server"
                    placeholder="https://push.example.org"
                    class="input w-full"
                />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.notificationToken') }}</legend>
                <div class="flex flex-wrap items-center gap-2">
                    <input
                        v-model="notificationToken"
                        type="password"
                        autocomplete="new-password"
                        class="input grow"
                        :aria-label="t('config.notificationToken')"
                        :disabled="clearToken"
                        :placeholder="
                            settings.notification_token_set ? t('config.tokenConfigured') : t('config.placeholderToken')
                        "
                    />
                    <label v-if="settings.notification_token_set" class="fieldset-label text-base-content">
                        <input v-model="clearToken" type="checkbox" class="checkbox checkbox-sm" />
                        {{ t('config.removeToken') }}
                    </label>
                </div>
            </fieldset>

            <UnsavedBar :dirty="isChanged()" :saving="saving" @save="save" @discard="getSettings" />
        </form>
    </div>
</template>
