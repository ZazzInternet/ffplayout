<script setup lang="ts">
import { useIndex } from '@/stores/index'

import SvgIcon from '@/components/utils/SvgIcon.vue'

const indexStore = useIndex()
</script>
<template>
    <div
        v-if="indexStore.showAlert"
        role="alert"
        class="alert fixed top-16 right-3 z-40 shadow-lg w-auto min-w-64 max-w-[90%] md:max-w-[50%] xl:max-w-[40%]"
        :class="`alert-${indexStore.alertVariant}`"
    >
        <SvgIcon :name="indexStore.alertVariant" />
        {{ indexStore.alertMsg }}
    </div>
</template>
