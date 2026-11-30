<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()

const mail = ref(configStore.configUser?.mail ?? '')
const newPass = ref('')
const confirmPass = ref('')
const currentPass = ref('')
const saving = ref(false)

const mismatch = computed(() => confirmPass.value !== '' && newPass.value !== confirmPass.value)
const changed = computed(() => mail.value !== (configStore.configUser?.mail ?? '') || newPass.value !== '')

async function save() {
    if (newPass.value !== confirmPass.value) {
        indexStore.msgAlert('error', t('user.mismatch'), 3)
        return
    }

    const passwordChanged = newPass.value !== ''
    saving.value = true

    await authStore.inspectToken()

    try {
        // The server asks for the current password before it changes the
        // password or the mail address of the own account.
        await configStore.setUserConfig({
            ...configStore.configUser,
            mail: mail.value,
            ...(passwordChanged ? { password: newPass.value } : {}),
            current_password: currentPass.value,
        })
        indexStore.msgAlert('success', t('user.updateSuccess'), 2)

        if (passwordChanged) {
            // The server ended all sessions of this account; log in again.
            await configStore.logout()
            return
        }

        await configStore.getUserConfig()
        newPass.value = ''
        confirmPass.value = ''
        currentPass.value = ''
    } catch (e) {
        indexStore.msgAlert('error', `${t('user.updateFailed')} ${e instanceof Error ? e.message : ''}`, 4)
    } finally {
        saving.value = false
    }
}
</script>
<template>
    <div class="w-full max-w-160">
        <h1 class="page-title">{{ t('settings.account') }}</h1>
        <p class="page-lead">{{ t('settings.accountHelp') }}</p>

        <form class="mt-6 flex flex-col gap-1" @submit.prevent="save">
            <div class="flex items-center gap-3 mb-3">
                <span class="account-avatar" aria-hidden="true">
                    {{ (configStore.configUser?.username ?? '?').charAt(0).toUpperCase() }}
                </span>
                <div class="min-w-0">
                    <div class="font-semibold truncate">{{ configStore.configUser?.username }}</div>
                    <div class="text-sm text-base-content/60">{{ t(`roles.${authStore.role || 'user'}`) }}</div>
                </div>
            </div>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.mail') }}</legend>
                <input v-model="mail" type="email" name="mail" autocomplete="email" class="input w-full" />
            </fieldset>

            <h2 class="section-title mt-6">{{ t('settings.changePassword') }}</h2>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.newPass') }}</legend>
                <input
                    v-model="newPass"
                    type="password"
                    name="new-password"
                    autocomplete="new-password"
                    class="input w-full"
                />
            </fieldset>
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('user.confirmPass') }}</legend>
                <input
                    v-model="confirmPass"
                    type="password"
                    name="confirm-password"
                    autocomplete="new-password"
                    class="input w-full"
                    :class="{ 'input-error': mismatch }"
                    :aria-invalid="mismatch"
                    aria-describedby="confirm-error"
                />
                <p v-if="mismatch" id="confirm-error" class="label text-error" role="alert">
                    {{ t('user.mismatch') }}
                </p>
            </fieldset>

            <fieldset class="fieldset mt-6">
                <legend class="fieldset-legend">{{ t('user.currentPass') }}</legend>
                <input
                    v-model="currentPass"
                    type="password"
                    name="current-password"
                    autocomplete="current-password"
                    class="input w-full"
                />
                <p class="label whitespace-normal">{{ t('user.currentPassHelp') }}</p>
            </fieldset>

            <div class="mt-5">
                <button class="btn btn-accent" type="submit" :disabled="!changed || mismatch || saving">
                    <span v-if="saving" class="loading loading-spinner loading-xs" />
                    {{ t('user.save') }}
                </button>
            </div>
        </form>
    </div>
</template>
<style scoped>
.account-avatar {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: 999px;
    background: color-mix(in oklab, var(--color-accent) 22%, transparent);
    font-size: 20px;
    font-weight: 700;
}
</style>
