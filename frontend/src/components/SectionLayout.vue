<script setup lang="ts">
import type { RouteLocationRaw } from 'vue-router'
import { useRoute } from 'vue-router'

export interface SectionItem {
    /** Route name; also decides which item is the current page. */
    name: string
    to: RouteLocationRaw
    label: string
    icon: string
}

export interface SectionGroup {
    label?: string
    items: SectionItem[]
}

defineProps<{
    /** Name of the area, shown above the navigation. */
    title: string
    /** What the area belongs to, for example the channel name. */
    context?: string
    groups: SectionGroup[]
}>()

const route = useRoute()
</script>
<template>
    <div class="section-layout">
        <aside class="section-aside">
            <div class="px-3 pt-1 pb-3 hidden lg:block">
                <div v-if="context" class="truncate text-xs text-base-content/60">{{ context }}</div>
                <div class="text-lg font-semibold leading-tight">{{ title }}</div>
            </div>
            <nav class="section-nav" :aria-label="title">
                <template v-for="(group, index) in groups" :key="index">
                    <div v-if="group.label" class="section-group">{{ group.label }}</div>
                    <RouterLink
                        v-for="item in group.items"
                        :key="item.name"
                        :to="item.to"
                        class="section-link"
                        :class="{ 'is-active': route.name === item.name }"
                        :aria-current="route.name === item.name ? 'page' : undefined"
                    >
                        <i :class="item.icon" aria-hidden="true" />
                        <span>{{ item.label }}</span>
                    </RouterLink>
                </template>
            </nav>
        </aside>
        <section class="section-content">
            <slot />
        </section>
    </div>
</template>
<style scoped>
.section-layout {
    display: flex;
    flex-direction: column;
    width: 100%;
}

.section-aside {
    flex: none;
    padding: 0.5rem;
    background: var(--color-base-100);
    border-bottom: 1px solid color-mix(in oklab, var(--color-base-content) 12%, transparent);
}

/* On small screens the navigation is one row that scrolls sideways. */
.section-nav {
    display: flex;
    gap: 0.25rem;
    overflow-x: auto;
    scrollbar-width: thin;
}

.section-group {
    display: none;
}

.section-link {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex: none;
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: 0.5rem;
    white-space: nowrap;
    color: color-mix(in oklab, var(--color-base-content) 75%, transparent);
    transition:
        background-color 150ms ease,
        color 150ms ease;
}

.section-link:hover {
    background: color-mix(in oklab, var(--color-base-content) 8%, transparent);
    color: var(--color-base-content);
}

.section-link.is-active {
    background: color-mix(in oklab, var(--color-accent) 16%, transparent);
    color: var(--color-base-content);
    font-weight: 600;
}

.section-link.is-active > i {
    color: var(--color-accent);
}

.section-content {
    flex: 1 1 auto;
    min-width: 0;
    padding: 1rem;
}

@media (min-width: 64rem) {
    .section-layout {
        flex-direction: row;
        height: calc(100vh - 52px);
    }

    .section-aside {
        width: 15rem;
        padding: 1rem 0.5rem;
        overflow-y: auto;
        border-bottom: 0;
        border-right: 1px solid color-mix(in oklab, var(--color-base-content) 12%, transparent);
    }

    .section-nav {
        flex-direction: column;
        overflow: visible;
    }

    .section-group {
        display: block;
        padding: 0.9rem 0.75rem 0.3rem;
        color: color-mix(in oklab, var(--color-base-content) 60%, transparent);
        font-size: 12px;
        font-weight: 600;
        letter-spacing: 0.04em;
        text-transform: uppercase;
    }

    .section-content {
        overflow: auto;
        padding: 1.5rem 2rem 3rem;
    }
}
</style>
