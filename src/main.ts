import { createApp } from "vue";
import App from "./App.vue";
import "./theme.css";
import "./styles.css";
import { initFocusNavigation, setBackHandler } from "./focus";
import { goBack } from "./store";

initFocusNavigation();
setBackHandler(goBack);

createApp(App).mount("#app");
