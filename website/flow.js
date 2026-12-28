const byId = id => document.getElementById(id);
const input = byId("input");
const latin = "qwertyuiop[]asdfghjkl;'zxcvbnm,./`";
const arabic = [..."ضصثقفغعهخحجدشسيبلاتنمكطئءؤر","لا",..."ىةوزظذ"];
const pairs = new Map();
[...latin].forEach((ch,i) => {
  pairs.set(ch,arabic[i]);
  pairs.set(arabic[i],ch);
});
function convert() {
  byId("output").textContent = (input.value.toLowerCase().match(/لا|./gu)||[]).map(ch => pairs.get(ch) ?? ch).join("");
}
input.oninput = convert;
document.querySelectorAll(".examples button").forEach(button=>{
  button.onclick = () => {input.value=button.textContent;convert();input.focus();};
});
convert();
const translated = document.querySelectorAll("[data-en]");
translated.forEach(el=>el.dataset.ar=el.textContent);
byId("language").onclick = ()=>{
  const en = document.documentElement.lang === "ar";
  document.documentElement.lang = en ? "en" : "ar";
  document.documentElement.dir = en ? "ltr" : "rtl";
  translated.forEach(el=>el.textContent=el.dataset[en?"en":"ar"]);
  byId("language").querySelector("span").textContent=en?"العربية":"English";
  document.querySelectorAll('a[href^="privacy"]').forEach(a=>a.href="privacy.html"+(en?"#en":""));
};
const samples=[["lvpfh","مرحبا"],["اثممخ","hello"],["a;vh","شكرا"],["صخقن","work"]];
let index=0;
const reduce=matchMedia("(prefers-reduced-motion: reduce)");
const sample=document.querySelector(".sample");
setInterval(()=>{
  if(document.hidden || reduce.matches || sample.getBoundingClientRect().bottom < 0)return;
  index=(index+1)%samples.length;
  sample.classList.remove("play");
  [byId("wrong").textContent,byId("right").textContent]=samples[index];
  void sample.offsetWidth;
  sample.classList.add("play");
},3300);
