document.addEventListener('click',function(e){
  if(!e.target.closest('.dd'))document.querySelectorAll('.dd.open').forEach(d=>d.classList.remove('open'))
});

function edIns(id,before,after){
  let t=document.getElementById(id);
  if(!t)return;
  let s=t.selectionStart,e=t.selectionEnd,v=t.value;
  t.value=v.substring(0,s)+before+v.substring(s,e)+after+v.substring(e);
  t.focus();
  t.selectionStart=s+before.length;
  t.selectionEnd=e+before.length;
}
