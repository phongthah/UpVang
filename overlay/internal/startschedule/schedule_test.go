package startschedule

import (
	"os"
	"path/filepath"
	"reflect"
	"sync"
	"testing"
	"time"
)

func at(day, hour, minute, second int) time.Time {
	return time.Date(2026, 12, day, hour, minute, second, 0, time.FixedZone("UTC+7", 7*3600))
}
func service(t *testing.T, path string, launch func(string) string) *Service {
	t.Helper()
	s, err := New(path, launch, nil)
	if err != nil {
		t.Fatal(err)
	}
	return s
}
func change(t *testing.T, s *Service, ids []string, clock string) {
	t.Helper()
	if err := s.Change(ids, clock); err != nil {
		t.Fatal(err)
	}
}
func tick(t *testing.T, s *Service, when time.Time) {
	t.Helper()
	if err := s.Tick(when); err != nil {
		t.Fatal(err)
	}
}

func TestExactLocalMinuteAndSelectedOnly(t *testing.T) {
	var calls []string
	s := service(t, filepath.Join(t.TempDir(), "schedule.json"), func(id string) string { calls = append(calls, id); return "started" })
	change(t, s, []string{"sv5-test"}, "04:00")
	change(t, s, []string{"sv1-test"}, "05:30")
	tick(t, s, at(18, 3, 59, 59))
	if len(calls) != 0 {
		t.Fatal(calls)
	}
	tick(t, s, at(18, 4, 0, 0))
	tick(t, s, at(18, 4, 0, 1))
	tick(t, s, at(18, 4, 1, 0))
	if !reflect.DeepEqual(calls, []string{"sv5-test"}) {
		t.Fatal(calls)
	}
	tick(t, s, at(18, 5, 30, 0))
	tick(t, s, at(19, 4, 0, 0))
	if !reflect.DeepEqual(calls, []string{"sv5-test", "sv1-test", "sv5-test"}) {
		t.Fatal(calls)
	}
}
func TestPersistenceAndRestartSameMinute(t *testing.T) {
	path := filepath.Join(t.TempDir(), "schedule.json")
	n := 0
	launch := func(string) string { n++; return "started" }
	s := service(t, path, launch)
	change(t, s, []string{"a"}, "04:00")
	tick(t, s, at(18, 4, 0, 1))
	s = service(t, path, launch)
	change(t, s, []string{"a"}, "04:00")
	tick(t, s, at(18, 4, 0, 35))
	if n != 1 || s.Snapshot()["a"].Result != "started" {
		t.Fatal(n, s.Snapshot())
	}
	tick(t, s, at(19, 4, 0, 0))
	if n != 2 {
		t.Fatal(n)
	}
}
func TestInvalidCancelAndReschedule(t *testing.T) {
	n := 0
	s := service(t, filepath.Join(t.TempDir(), "schedule.json"), func(string) string { n++; return "started" })
	for _, clock := range []string{"4:00", "24:00", "12:60", "04:00:00", " 04:00"} {
		if s.Change([]string{"a"}, clock) == nil {
			t.Fatal(clock)
		}
	}
	if s.Change(nil, "04:00") == nil {
		t.Fatal("empty selection")
	}
	change(t, s, []string{"a"}, "04:00")
	change(t, s, []string{"a"}, "")
	tick(t, s, at(18, 4, 0, 0))
	if n != 0 {
		t.Fatal(n)
	}
	change(t, s, []string{"a"}, "04:01")
	tick(t, s, at(18, 4, 1, 0))
	if n != 1 {
		t.Fatal(n)
	}
	change(t, s, []string{"a"}, "04:02")
	tick(t, s, at(18, 4, 2, 0))
	if n != 2 {
		t.Fatal(n)
	}
}
func TestMissedMinuteAndLaunchError(t *testing.T) {
	n := 0
	s := service(t, filepath.Join(t.TempDir(), "schedule.json"), func(string) string { n++; return "Lỗi mở tab" })
	change(t, s, []string{"a"}, "04:00")
	tick(t, s, at(18, 4, 1, 0))
	if n != 0 {
		t.Fatal(n)
	}
	tick(t, s, at(19, 4, 0, 0))
	tick(t, s, at(19, 4, 0, 10))
	if n != 1 || s.Snapshot()["a"].Result != "Lỗi mở tab" {
		t.Fatal(n, s.Snapshot())
	}
}
func TestConcurrentTicksClaimOnce(t *testing.T) {
	n := 0
	s := service(t, filepath.Join(t.TempDir(), "schedule.json"), func(string) string { n++; return "started" })
	change(t, s, []string{"a"}, "04:00")
	var wg sync.WaitGroup
	for i := 0; i < 20; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			if err := s.Tick(at(18, 4, 0, 0)); err != nil {
				t.Error(err)
			}
		}()
	}
	wg.Wait()
	if n != 1 {
		t.Fatal(n)
	}
}
func TestFailedPersistenceDoesNotLaunch(t *testing.T) {
	dir := t.TempDir()
	sub := filepath.Join(dir, "sub")
	if err := os.Mkdir(sub, 0700); err != nil {
		t.Fatal(err)
	}
	n := 0
	s := service(t, filepath.Join(sub, "schedule.json"), func(string) string { n++; return "started" })
	change(t, s, []string{"a"}, "04:00")
	if err := os.RemoveAll(sub); err != nil {
		t.Fatal(err)
	}
	if s.Tick(at(18, 4, 0, 0)) == nil || n != 0 {
		t.Fatal(n)
	}
}
func TestRealClockLoopAndStop(t *testing.T) {
	// A mock launcher observes the actual wall clock, not a real game process.
	calls := make(chan time.Time, 4)
	s := service(t, filepath.Join(t.TempDir(), "schedule.json"), func(string) string { calls <- time.Now(); return "started" })
	now := time.Now()
	if now.Second() >= 57 {
		time.Sleep(time.Duration(61-now.Second()) * time.Second)
		now = time.Now()
	}
	change(t, s, []string{"a"}, now.Format("15:04"))
	s.Start()
	defer s.Stop()
	select {
	case got := <-calls:
		if got.Format("15:04") != now.Format("15:04") {
			t.Fatal(got, now)
		}
	case <-time.After(3 * time.Second):
		t.Fatal("no launch")
	}
	select {
	case <-calls:
		t.Fatal("duplicate")
	case <-time.After(1200 * time.Millisecond):
	}
	s.Stop()
}
