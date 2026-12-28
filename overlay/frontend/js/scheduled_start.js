/* Daily account start schedules; the backend owns the timer and persistence. */
window.START_SCHEDULE = {
 async open() {
  try {
   const data = await API.req('/api/accounts/start-schedules');
   if (!data.ok) throw new Error(data.error || 'Không đọc được lịch');
   const entries = data.schedules || {};
   const rows = APP_STATE.snapshot.accounts || [];
   const selected = new Set(APP_STATE.selectedIds);
   const common = [...selected].map(id => entries[id]?.time || '');
   const initial = common.length && common.every(t => t === common[0]) && common[0] ? common[0] : '04:00';
   const known = new Set(rows.map(row => row.account.id));
   const lines = rows.map(row => {
    const id = row.account.id;
    const e = Object.prototype.hasOwnProperty.call(entries, id) ? entries[id] : {};
    return `<tr><td><input type="checkbox" data-schedule-id="${FMT.esc(id)}" ${selected.has(id) ? 'checked' : ''}></td>
     <td>${FMT.esc(row.display_label || 'Tài khoản')}<div class="text-muted">${FMT.esc(row.server_name || row.account.server || '')}</div></td>
     <td>${FMT.esc(e.time || '—')}</td><td>${FMT.esc([e.last_day, e.result].filter(Boolean).join(' · ') || '—')}</td></tr>`;
   });
   for (const id of Object.keys(entries).filter(id => !known.has(id))) {
    lines.push(`<tr><td><input type="checkbox" data-schedule-id="${FMT.esc(id)}"></td><td>Tài khoản đã xóa</td><td>${FMT.esc(entries[id].time)}</td><td>Có thể hủy lịch</td></tr>`);
   }
   MODALS.open(`<div class="modal-header"><strong>⏰ Hẹn giờ mở tab</strong><button class="btn btn-sm" onclick="MODALS.close()">✕</button></div>
    <div class="modal-body" id="scheduledStartBody">
    <p>Giờ máy chạy QLTK: <strong>${FMT.esc(data.local_time)}</strong></p>
    <p class="text-muted">Chọn tài khoản, đặt giờ 24h và lưu. Lặp mỗi ngày; dùng chế độ chạy và cài đặt đã lưu. Chọn chế độ chạy hiện để mở cửa sổ game. Bỏ tích Bật hẹn giờ rồi lưu để tắt lịch. QLTK phải đang chạy.</p>
    <label style="display:flex;align-items:center;gap:8px;margin:12px 0"><input type="checkbox" id="scheduledStartEnabled"> <strong>Bật hẹn giờ cho tài khoản được chọn</strong></label>
    <div class="form-field"><label for="scheduledStartTime">Giờ mở (HH:mm)</label><input id="scheduledStartTime" type="time" value="${FMT.esc(initial)}" required></div>
    <div style="max-height:300px;overflow:auto;margin-top:10px"><table class="data-table"><thead><tr><th>Chọn</th><th>Tài khoản / Server</th><th>Lịch</th><th>Lần xử lý gần nhất</th></tr></thead><tbody>${lines.join('') || '<tr><td colspan="4">Chưa có tài khoản</td></tr>'}</tbody></table></div>
    <p class="text-muted">Không mở lại tài khoản đang chạy; nếu lỡ phút hẹn hoặc mở lỗi, lịch tiếp tục vào ngày sau. Hủy lịch không đóng tab đang chạy.</p></div>
    <div class="modal-footer"><button class="btn" id="scheduledStartRefresh">Làm mới</button><button class="btn btn-danger" id="scheduledStartRemove">Hủy lịch chọn</button><button class="btn btn-primary" id="scheduledStartSave">Lưu cài đặt</button></div>`);
   const body = document.getElementById('scheduledStartBody');
   const save = document.getElementById('scheduledStartSave');
   const remove = document.getElementById('scheduledStartRemove');
   const refresh = document.getElementById('scheduledStartRefresh');
   const enabled = body.querySelector('#scheduledStartEnabled');
   const clockInput = body.querySelector('#scheduledStartTime');
   const selectedInputs = () => [...body.querySelectorAll('[data-schedule-id]:checked')];
   const updateSelection = () => {
    const chosen = selectedInputs().map(el => entries[el.dataset.scheduleId]?.time || '');
    const active = chosen.filter(Boolean);
    enabled.checked = active.length > 0 && active.length === chosen.length;
    enabled.indeterminate = active.length > 0 && active.length !== chosen.length;
    clockInput.disabled = !enabled.checked;
    if (active.length && active.every(t => t === active[0])) clockInput.value = active[0];
   };
   for (const input of body.querySelectorAll('[data-schedule-id]')) input.onchange = updateSelection;
   updateSelection();
   enabled.onchange = () => { enabled.indeterminate = false; clockInput.disabled = !enabled.checked; };
   const submit = async (isRemove) => {
    const ids = [...body.querySelectorAll('[data-schedule-id]:checked')].map(el => el.dataset.scheduleId);
    const clock = body.querySelector('#scheduledStartTime').value;
    if (!ids.length) return FMT.toast('Chọn ít nhất một tài khoản', 'warn');
    if (!isRemove && !/^([01]\d|2[0-3]):[0-5]\d$/.test(clock)) return FMT.toast('Giờ không hợp lệ', 'warn');
    save.disabled = remove.disabled = refresh.disabled = true;
    try {
     const res = await API.req('/api/accounts/start-schedules', 'POST', {ids, time:clock, remove:isRemove});
     if (!res.ok) throw new Error(res.error || 'Không lưu được lịch');
     FMT.toast(isRemove ? 'Đã hủy lịch' : 'Đã lưu lịch mở tab', 'success');
     if (body.isConnected && !document.getElementById('modalBackdrop').classList.contains('hidden')) MODALS.close();
    } catch (e) { FMT.toast(e.message, 'error'); }
    finally { save.disabled = remove.disabled = refresh.disabled = false; }
   };
   save.onclick = () => { if (enabled.indeterminate) return FMT.toast('Chọn bật hoặc tắt hẹn giờ trước khi lưu', 'warn'); return submit(!enabled.checked); };
   remove.onclick = () => submit(true);
   refresh.onclick = () => { APP_STATE.selectedIds = new Set(selectedInputs().map(el => el.dataset.scheduleId).filter(id => known.has(id))); return this.open(); };
  } catch (e) { FMT.toast(e.message, 'error'); }
 }
};
