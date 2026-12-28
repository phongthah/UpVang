package main

import (
	"fmt"
	"net/http"
	"path/filepath"
	"time"

	"auto-up-sm-pro/internal/startschedule"
)

type scheduleService = startschedule.Service

func (a *App) initScheduledStarts() error {
	s, err := startschedule.New(filepath.Join(a.Store.DataDir(), "start_schedules.json"), func(id string) string {
		started, err := a.Manager.StartScheduledAccount(id)
		if err != nil {
			a.Manager.AddLog("ERROR", "HỆ THỐNG", "Hẹn mở tab: không thể khởi chạy; xem lỗi mở tab trong nhật ký")
			return "Lỗi mở tab"
		}
		if !started {
			a.Manager.AddLog("INFO", "HỆ THỐNG", "Hẹn mở tab: bỏ qua tài khoản đã chạy, bị tắt hoặc đã xóa")
			return "Bỏ qua"
		}
		a.Manager.AddLog("INFO", "HỆ THỐNG", "Hẹn mở tab: đã gọi luồng mở tài khoản")
		return "Đã gọi mở tab"
	}, func(err error) { a.Manager.AddLog("ERROR", "HỆ THỐNG", "Lỗi lưu lịch mở tab: "+err.Error()) })
	if err != nil {
		return fmt.Errorf("không đọc được lịch mở tab: %w", err)
	}
	a.scheduled = s
	return nil
}

func (a *App) handleScheduledStarts(w http.ResponseWriter, r *http.Request) {
	if a.scheduled == nil {
		writeJSONError(w, http.StatusServiceUnavailable, "Bộ hẹn giờ chưa sẵn sàng")
		return
	}
	switch r.Method {
	case http.MethodGet:
	case http.MethodPost:
		var req struct {
			IDs    []string `json:"ids"`
			Time   string   `json:"time"`
			Remove bool     `json:"remove"`
		}
		if err := decodeJSON(r, &req); err != nil || len(req.IDs) == 0 {
			writeJSONError(w, http.StatusBadRequest, "Chọn ít nhất một tài khoản")
			return
		}
		if req.Remove {
			req.Time = ""
		} else {
			if !startschedule.ValidTime(req.Time) {
				writeJSONError(w, http.StatusBadRequest, "Giờ không hợp lệ (HH:mm)")
				return
			}
			for _, id := range req.IDs {
				if _, ok := a.Store.GetAccountByID(id); !ok {
					writeJSONError(w, http.StatusBadRequest, "Tài khoản không còn tồn tại")
					return
				}
			}
		}
		if err := a.scheduled.Change(req.IDs, req.Time); err != nil {
			writeJSONError(w, http.StatusInternalServerError, "Không lưu được lịch: "+err.Error())
			return
		}
	default:
		writeJSONError(w, http.StatusMethodNotAllowed, "Chỉ hỗ trợ GET và POST")
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "schedules": a.scheduled.Snapshot(), "local_time": time.Now().Format("2006-01-02 15:04:05 MST")})
}
