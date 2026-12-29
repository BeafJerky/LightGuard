import { createApp } from 'vue';
import '@lightguard/lightui/styles.css';
import '../../../src/product/desktop/apps.css';
import '../../shared/plugin.css';
import { initPluginRuntime } from '@lightguard/plugin-sdk';
import Root from './Root.vue';

void initPluginRuntime().then(() => {
  createApp(Root).mount('#app');
});
