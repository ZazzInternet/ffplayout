import { cloneDeep } from 'es-toolkit/object'
import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'
import { useConfig } from '@/stores/config'
import type { LiveInput } from '@/types/playout_config'

const jsonHeaders = { 'Content-Type': 'application/json' }

/**
 * Live inputs of the selected channel. They are stored with the playout
 * configuration, which this store reads and writes for the ingest part only.
 */
export const useIngest = defineStore('ingest', {
    state: () => ({
        isLoading: false,
    }),

    getters: {
        inputs(): LiveInput[] {
            return useConfig().playoutSaved.ingest?.listeners ?? []
        },
    },

    actions: {
        async load() {
            this.isLoading = true

            try {
                await useConfig().getPlayoutConfig()
            } finally {
                this.isLoading = false
            }
        },

        /** Stores the given list in place of the saved live inputs. */
        async replace(listeners: LiveInput[]) {
            const configStore = useConfig()
            const config = cloneDeep(configStore.playoutSaved)

            config.ingest = { listeners }
            this.isLoading = true

            try {
                await configStore.setPlayoutConfig(config, 'ingest')
                await configStore.getPlayoutConfig()
            } finally {
                this.isLoading = false
            }
        },

        /** Creates or updates a live input and returns its stored form. */
        async save(input: LiveInput): Promise<LiveInput | undefined> {
            const listeners = cloneDeep(this.inputs)
            const index = input.id ? listeners.findIndex((item) => item.id === input.id) : -1

            if (index < 0) {
                listeners.push({ ...input, id: 0 })
            } else {
                listeners[index] = input
            }

            await this.replace(listeners)

            return this.inputs.find((item) => (input.id ? item.id === input.id : item.identifier === input.identifier))
        },

        async remove(id: number) {
            await this.replace(cloneDeep(this.inputs).filter((item) => item.id !== id))
        },

        /** A listener address on a free port, protected by a random key. */
        generateLink(backend: string): Promise<IngestLink> {
            const channel = useConfig().channels[useConfig().i]?.id

            return authFetch<IngestLink>(`/api/ingest/${channel}/link?backend=${encodeURIComponent(backend)}`)
        },

        /** Gives a live input more time; see the backend for what that changes. */
        async extend(id: number, minutes: number): Promise<IngestExtension> {
            const configStore = useConfig()
            const channel = configStore.channels[configStore.i]?.id
            const extension = await authFetch<IngestExtension>(`/api/control/${channel}/ingest/extend`, {
                method: 'POST',
                headers: jsonHeaders,
                body: JSON.stringify({ listener_id: id, minutes }),
            })

            for (const config of [configStore.playoutSaved, configStore.playout]) {
                const input = config.ingest?.listeners.find((item) => item.id === id)

                if (input) input.valid_until = extension.valid_until
            }

            return extension
        },
    },
})
