<script setup lang="ts">
import { ref } from "vue";
import { Check, MoreHorizontal } from "lucide-vue-next";
import { useLanguage } from "../composables/useLanguage";
import { DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuItem, DropdownMenuItemIndicator, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuSeparator, DropdownMenuTrigger } from "reka-ui";

defineProps<{ launchAtLogin: boolean; hideDockIcon: boolean; showDockOption: boolean; disabled: boolean }>();
const emit = defineEmits<{ openHelp: []; setLaunchAtLogin: [enabled: boolean]; setHideDockIcon: [enabled: boolean] }>();
const open = ref(false);
const { translate } = useLanguage();
</script>

<template>
  <DropdownMenuRoot v-model:open="open">
    <DropdownMenuTrigger as-child><button class="icon-button" type="button" :aria-label="translate('moreMenuLabel')" :title="translate('moreMenuLabel')"><MoreHorizontal :size="18" aria-hidden="true" /></button></DropdownMenuTrigger>
    <DropdownMenuPortal><DropdownMenuContent class="menu-popover secondary-menu" align="end" :side-offset="8">
      <DropdownMenuCheckboxItem class="menu-item settings-menu-item" :model-value="launchAtLogin" :disabled="disabled" @update:model-value="emit('setLaunchAtLogin', $event === true)">
        <span>{{ translate('autoLaunch') }}</span><span class="menu-item-indicator" aria-hidden="true"><DropdownMenuItemIndicator><Check :size="14" /></DropdownMenuItemIndicator></span>
      </DropdownMenuCheckboxItem>
      <DropdownMenuCheckboxItem v-if="showDockOption" class="menu-item settings-menu-item" :model-value="hideDockIcon" :disabled="disabled" @update:model-value="emit('setHideDockIcon', $event === true)">
        <span>{{ translate('hideDockIcon') }}</span><span class="menu-item-indicator" aria-hidden="true"><DropdownMenuItemIndicator><Check :size="14" /></DropdownMenuItemIndicator></span>
      </DropdownMenuCheckboxItem>
      <DropdownMenuSeparator class="menu-separator" />
      <DropdownMenuItem class="menu-item" @select="emit('openHelp')"><span>{{ translate('helpMenuItem') }}</span></DropdownMenuItem>
    </DropdownMenuContent></DropdownMenuPortal>
  </DropdownMenuRoot>
</template>
