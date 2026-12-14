import { createApp } from 'vue';
import { createPinia } from 'pinia';
import '@fontsource/inter/400.css';
import '@fontsource/inter/500.css';
import '@fontsource/inter/600.css';
import '@fontsource/jetbrains-mono/400.css';
import '@fontsource/jetbrains-mono/500.css';
import 'katex/dist/katex.min.css';
import './styles/theme.css';
import { ipc } from './services/tauri';
import App from './App.vue';

const app = createApp(App);
app.config.errorHandler = (err, _instance, info) => {
  const msg = err instanceof Error ? `${err.message} (${info})` : `${String(err)} (${info})`;
  void ipc.logFrontendError('vue', msg).catch(() => {});
};
app.use(createPinia());
app.mount('#app');
