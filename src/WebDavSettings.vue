<script lang="ts">
import { ref } from 'vue';

// A transfer can finish after the user leaves the settings page.
const working = ref('');
const status = ref('');
const failed = ref(false);
</script>

<script setup lang="ts">
import { computed, onMounted } from 'vue';
import { Cloud, CloudDownload, CloudUpload, LoaderCircle } from 'lucide-vue-next';
import { command, desktop } from './api';

const props = defineProps<{ refresh: () => Promise<void>; disabled: boolean }>();
const defaults = { server: 'https://dav.jianguoyun.com/dav/', root: 'r-scripto-box', name: 'default', username: '', password: '' };
type Profile = typeof defaults;
type Result = { scripts: number; backup?: string; warnings?: string[] };
const saved = ref<Profile | null>(null);
const profile = ref({ ...defaults });
const reuse = computed(() => saved.value?.server === profile.value.server && saved.value.username === profile.value.username);
const ready = computed(() => desktop && !working.value && profile.value.server && profile.value.root && profile.value.name && profile.value.username && (profile.value.password || reuse.value));

onMounted(async () => {
  if (!desktop) return;
  try {
    saved.value = await command<Profile | null>('webdav_sync', { action: 'load' });
    if (saved.value) profile.value = { ...saved.value };
  } catch (error) {
    failed.value = true;
    status.value = String(error);
  }
});

async function sync(action: 'save' | 'clear' | 'test' | 'upload' | 'download') {
  if (working.value) return;
  working.value = action;
  failed.value = false;
  status.value = '';
  try {
    const result = await command<Result>('webdav_sync', { action, profile: action === 'clear' ? null : { ...profile.value } });
    if (action === 'clear') {
      saved.value = null;
      profile.value = { ...defaults };
      status.value = '已清除本机同步配置，远程备份已保留。';
    } else if (action === 'save') {
      profile.value.password = '';
      saved.value = { ...profile.value };
      status.value = '同步配置已保存，密码由当前 Windows 账户加密保护。';
    } else if (action === 'test') {
      status.value = 'WebDAV 连接成功。';
    } else if (action === 'upload') {
      status.value = `已上传 ${result.scripts} 个脚本至 ${profile.value.name}.zip。`;
      if (result.warnings?.length) status.value += `${result.warnings.length} 个文件缺失。首项为 ${result.warnings[0]}`;
    } else {
      await props.refresh();
      status.value = `已恢复 ${result.scripts} 个脚本，请重新检测解释器并按需重建环境。本机原数据已备份至 ${result.backup}`;
    }
  } catch (error) {
    failed.value = true;
    status.value = String(error);
  } finally {
    working.value = '';
  }
}
</script>

<template>
  <section class="surface settings-card">
    <div class="settings-card-heading">
      <span class="overview-icon lilac"><Cloud :size="20" /></span>
      <div><h2>WebDAV 同步</h2><p>手动备份或恢复脚本、标签、运行配置与历史记录。</p></div>
    </div>
    <label class="form-field">服务器地址<input v-model.trim="profile.server" :disabled="!!working" type="url" spellcheck="false" /></label>
    <div class="dav-fields">
      <label class="form-field">远程根目录<input v-model.trim="profile.root" :disabled="!!working" /></label>
      <label class="form-field">同步配置名<input v-model.trim="profile.name" :disabled="!!working" /></label>
      <label class="form-field">账号<input v-model.trim="profile.username" :disabled="!!working" autocomplete="off" placeholder="邮箱或用户名" /></label>
      <label class="form-field">密码<input v-model="profile.password" :disabled="!!working" type="password" autocomplete="off" :placeholder="reuse ? '已保存，留空沿用' : '坚果云请用应用密码'" /></label>
    </div>
    <div class="backup-buttons">
      <button class="button small" :disabled="!ready" @click="sync('test')">测试连接</button>
      <button class="button small" :disabled="!ready" @click="sync('save')">保存同步配置</button>
      <button v-if="saved" class="text-button" :disabled="!!working" @click="sync('clear')">清除本机配置</button>
    </div>
    <p class="settings-note">完整数据包包含原始文件、日志和本地备份，可能含有敏感内容。仅向可信服务器上传。WebDAV 账号与密码仅保存在本机。</p>
    <div class="backup-buttons">
      <button class="button primary" :disabled="!ready || disabled" @click="sync('upload')"><CloudUpload :size="16" />上传备份</button>
      <button class="button" :disabled="!ready || disabled" @click="sync('download')"><CloudDownload :size="16" />下载并恢复</button>
    </div>
    <p v-if="working" class="settings-note" role="status"><LoaderCircle class="spin" :size="14" /> {{ working === 'upload' ? '正在备份…' : working === 'download' ? '正在下载并准备恢复…' : '正在处理…' }}</p>
    <p v-else-if="status" class="data-path" :class="{ 'warning-text': failed }" role="status">{{ status }}</p>
  </section>
</template>

<style scoped>
.dav-fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 12px; }
.data-path.warning-text { color: var(--amber); }
</style>
