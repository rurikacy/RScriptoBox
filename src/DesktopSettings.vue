<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { Monitor } from 'lucide-vue-next';
import { command, desktop } from './api';

interface Preferences {
  editor: { mode: 'vscode' | 'system' | 'custom'; path?: string };
  closeToTray: boolean;
}
const prefs = ref<Preferences>({ editor: { mode: 'vscode' }, closeToTray: false });
const busy = ref(false);
const error = ref('');

async function applyChoice(choice?: string) {
  busy.value = true;
  error.value = '';
  try {
    prefs.value = choice
      ? await command<Preferences>('update_desktop_preferences', { choice })
      : await command<Preferences>('get_desktop_preferences');
  } catch (reason) { error.value = String(reason); }
  finally { busy.value = false; }
}

onMounted(() => { if (desktop) void applyChoice(); });
</script>

<template>
  <section class="surface settings-card">
    <div class="settings-card-heading">
      <span class="overview-icon lilac"><Monitor :size="20" /></span>
      <div><h2>桌面偏好</h2><p>{{ desktop ? '更改后立即在本机生效。' : '请在桌面客户端中修改。' }}</p></div>
    </div>
    <div class="setting-row">
      <label for="script-editor">默认脚本编辑器<small v-if="prefs.editor.mode === 'vscode'">找不到 VS Code 时使用系统编辑器</small></label>
      <select id="script-editor" :value="prefs.editor.mode" :disabled="!desktop || busy" @change="applyChoice(($event.target as HTMLSelectElement).value)">
        <option value="vscode">优先使用 VS Code</option>
        <option value="system">系统编辑器</option>
        <option value="custom">自定义编辑器…</option>
      </select>
    </div>
    <div v-if="prefs.editor.path" class="setting-row">
      <span class="data-path">{{ prefs.editor.path }}</span>
      <button class="button small" :disabled="busy" @click="applyChoice('custom')">重新选择</button>
    </div>
    <div class="setting-row">
      <label for="close-main">关闭主窗口时<small v-if="prefs.closeToTray">任务继续运行，右键托盘图标可退出</small></label>
      <select id="close-main" :value="prefs.closeToTray ? 'tray' : 'exit'" :disabled="!desktop || busy" @change="applyChoice(($event.target as HTMLSelectElement).value)">
        <option value="exit">退出程序</option>
        <option value="tray">最小化到托盘</option>
      </select>
    </div>
    <div v-if="error" role="alert" class="inline-error">{{ error }}</div>
  </section>
</template>
