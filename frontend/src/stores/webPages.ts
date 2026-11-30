import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'

const jsonHeaders = { 'Content-Type': 'application/json' }

/** Web pages of the selected channel, shared by the media view and the player. */
export const useWebPages = defineStore('webPages', {
    state: () => ({
        channel: 0,
        pages: [] as WebPage[],
        isLoading: false,
        /** Id of the stored page whose test is running; 0 when none is. */
        testingId: 0,
    }),

    actions: {
        async load(channel: number | undefined) {
            if (!channel) return

            this.isLoading = true

            try {
                const pages = await authFetch<WebPage[]>(`/api/web/${channel}`)

                this.channel = channel
                this.pages = pages
            } finally {
                this.isLoading = false
            }
        },

        /** Creates or updates a page and returns its stored form. */
        async save(channel: number, page: WebPage): Promise<WebPage> {
            if (page.id) {
                await authFetch(`/api/web/${channel}/${page.id}`, {
                    method: 'PUT',
                    headers: jsonHeaders,
                    body: JSON.stringify(page),
                })
                await this.load(channel)

                return this.pages.find((item) => item.id === page.id) ?? page
            }

            const created = await authFetch<WebPage>(`/api/web/${channel}`, {
                method: 'POST',
                headers: jsonHeaders,
                body: JSON.stringify(page),
            })

            await this.load(channel)

            return created
        },

        async remove(channel: number, id: number) {
            await authFetch(`/api/web/${channel}/${id}`, { method: 'DELETE' })
            await this.load(channel)
        },

        async test(channel: number, page: WebPage): Promise<WebPageTest> {
            this.testingId = page.id

            try {
                return await authFetch<WebPageTest>(`/api/web/${channel}/test`, {
                    method: 'POST',
                    headers: jsonHeaders,
                    body: JSON.stringify(page),
                })
            } finally {
                this.testingId = 0
            }
        },
    },
})
