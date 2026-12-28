package manager

import (
	"errors"
	"fmt"
)

var errScheduledStartSkipped = errors.New("tài khoản đã chạy, đang khởi động hoặc đang được tự kết nối lại")

// StartScheduledAccount shares the normal launch pipeline and saved configuration.
// Unlike a manual launch, it must not start a duplicate or a disabled account.
func (m *Manager) StartScheduledAccount(id string) (bool, error) {
	acc, ok := m.store.GetAccountByID(id)
	if !ok || !acc.Enabled {
		return false, nil
	}
	headless := m.store.GetSettings().Headless
	switch acc.RunMode {
	case "visible":
		headless = false
	case "headless":
		headless = true
	}
	err := m.startOneInternal(id, headless, false, true)
	if errors.Is(err, errScheduledStartSkipped) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("khởi chạy theo lịch: %w", err)
	}
	return true, nil
}
