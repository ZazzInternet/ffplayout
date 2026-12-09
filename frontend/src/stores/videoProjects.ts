import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'

const jsonHeaders = { 'Content-Type': 'application/json' }

export type VideoAssetKind = 'image' | 'voice' | 'music' | 'sample'

/** What a client may store of a project; the rest is set by the server. */
export type VideoProjectDraft = Pick<VideoProject, 'name' | 'seconds' | 'briefing' | 'images' | 'scenes' | 'audio'>

/** Video projects of the selected channel. */
export const useVideoProjects = defineStore('videoProjects', {
    state: () => ({
        channel: 0,
        projects: [] as VideoProject[],
        options: {
            script: false,
            voice: false,
            video: false,
            clip_seconds: [],
            clip_price: null,
            max_clips: 6,
            max_scenes: 12,
            cost_month: 0,
            voices: [],
            voice_style: false,
            voice_cloning: false,
            voice_languages: [],
            samples: [],
            music: [],
        } as VideoOptions,
        isLoading: false,
    }),

    actions: {
        async load(channel: number | undefined) {
            if (!channel) return

            this.isLoading = true

            try {
                const [projects, options] = await Promise.all([
                    authFetch<VideoProject[]>(`/api/video/${channel}`),
                    authFetch<VideoOptions>(`/api/video/${channel}/options`),
                ])

                this.channel = channel
                this.projects = projects
                this.options = options
            } finally {
                this.isLoading = false
            }
        },

        /** Puts the stored form of a project into the list. */
        keep(project: VideoProject): VideoProject {
            const index = this.projects.findIndex((item) => item.id === project.id)

            if (index === -1) this.projects.unshift(project)
            else this.projects[index] = project

            return project
        },

        async get(channel: number, id: number): Promise<VideoProject> {
            return this.keep(await authFetch<VideoProject>(`/api/video/${channel}/${id}`))
        },

        /** Creates a project, or updates the one with `id`. */
        async save(channel: number, id: number, draft: VideoProjectDraft): Promise<VideoProject> {
            const project = await authFetch<VideoProject>(
                id ? `/api/video/${channel}/${id}` : `/api/video/${channel}`,
                {
                    method: id ? 'PUT' : 'POST',
                    headers: jsonHeaders,
                    body: JSON.stringify(draft),
                },
            )

            return this.keep(project)
        },

        /** Deletes a project; asked to, also the video that was made from it. */
        async remove(channel: number, id: number, removeVideo = false) {
            await authFetch(`/api/video/${channel}/${id}?remove_video=${removeVideo}`, { method: 'DELETE' })

            this.projects = this.projects.filter((project) => project.id !== id)
        },

        /** Adds a picture, a recording or music to a project. */
        async upload(channel: number, id: number, kind: VideoAssetKind, file: File): Promise<VideoProject> {
            const body = new FormData()

            body.append('file', file, file.name)

            const project = await authFetch<VideoProject>(`/api/video/${channel}/${id}/asset?kind=${kind}`, {
                method: 'POST',
                body,
            })

            return this.keep(project)
        },

        /** Starts filming one scene: a new one, or one again in its place. */
        async filmScene(
            channel: number,
            id: number,
            scene: { prompt: string; position?: number; replace: boolean; seconds?: number },
        ): Promise<VideoRenderStatus> {
            return authFetch<VideoRenderStatus>(`/api/video/${channel}/${id}/scene`, {
                method: 'POST',
                headers: jsonHeaders,
                body: JSON.stringify(scene),
            })
        },

        /** Starts changing the video as wished; only what changes is filmed. */
        async revise(channel: number, id: number, wish: string): Promise<VideoRenderStatus> {
            return authFetch<VideoRenderStatus>(`/api/video/${channel}/${id}/revise`, {
                method: 'POST',
                headers: jsonHeaders,
                body: JSON.stringify({ wish }),
            })
        },

        /** Starts filming the whole video of a project with the AI video model. */
        async generateClips(channel: number, id: number, narration: boolean): Promise<VideoRenderStatus> {
            return authFetch<VideoRenderStatus>(`/api/video/${channel}/${id}/clips`, {
                method: 'POST',
                headers: jsonHeaders,
                body: JSON.stringify({ narration }),
            })
        },

        /** Lets the AI voice speak the stored narration. */
        async speak(channel: number, id: number): Promise<VideoProject> {
            return this.keep(await authFetch<VideoProject>(`/api/video/${channel}/${id}/voice`, { method: 'POST' }))
        },

        async render(channel: number, id: number): Promise<VideoRenderStatus> {
            return authFetch<VideoRenderStatus>(`/api/video/${channel}/${id}/render`, { method: 'POST' })
        },

        async renderStatus(channel: number, id: number): Promise<VideoRenderStatus> {
            return authFetch<VideoRenderStatus>(`/api/video/${channel}/${id}/status`)
        },
    },
})
