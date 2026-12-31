import { createPinia } from 'pinia';
import { createApp } from 'vue';
import App from './App.vue';
import './styles/tokens.css';
import './styles/base.css';
import './styles/codemirror.css';

const app = createApp(App);
app.use(createPinia());
app.mount('#app');
