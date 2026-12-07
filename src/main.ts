import { createApp } from "vue";
import App from "./App.vue";
import SelectionPopover from "./components/selection/SelectionPopover.vue";
// Inter 可变字体随包自托管，离线可用；仅含西文子集，中文由回退字体渲染
import "@fontsource-variable/inter/wght.css";
import "./styles.css";
import "./components/selection/selection.css";
import { injectIconSprite } from "./ui/icons";

injectIconSprite();
const isSelectionWindow = new URLSearchParams(window.location.search).get("window") === "selection";
if (isSelectionWindow) {
  document.documentElement.classList.add("is-selection-window");
}
createApp(isSelectionWindow ? SelectionPopover : App).mount("#app");
