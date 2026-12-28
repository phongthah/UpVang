// Package startschedule implements persistent, local-clock daily account starts.
package startschedule

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"sync"
	"time"
)

type Entry struct {
	Time    string `json:"time"`
	LastDay string `json:"last_day,omitempty"`
	Result  string `json:"result,omitempty"`
}

type Service struct {
	mu        sync.Mutex
	path      string
	entries   map[string]Entry
	launch    func(string) string
	report    func(error)
	stop      chan struct{}
	done      chan struct{}
	lifecycle sync.Mutex
	started   bool
	closed    bool
}

func ValidTime(value string) bool {
	t, err := time.Parse("15:04", value)
	return err == nil && t.Format("15:04") == value
}

func New(path string, launch func(string) string, report func(error)) (*Service, error) {
	s := &Service{path: path, entries: map[string]Entry{}, launch: launch, report: report, stop: make(chan struct{}), done: make(chan struct{})}
	data, err := os.ReadFile(path)
	if os.IsNotExist(err) {
		return s, nil
	}
	if err != nil {
		return nil, err
	}
	if err := json.Unmarshal(data, &s.entries); err != nil {
		return nil, err
	}
	if s.entries == nil {
		return nil, fmt.Errorf("invalid schedule file")
	}
	for id, e := range s.entries {
		if id == "" || !ValidTime(e.Time) {
			return nil, fmt.Errorf("invalid schedule entry")
		}
	}
	return s, nil
}

func clone(src map[string]Entry) map[string]Entry {
	out := make(map[string]Entry, len(src))
	for id, e := range src {
		out[id] = e
	}
	return out
}
func (s *Service) Snapshot() map[string]Entry {
	s.mu.Lock()
	defer s.mu.Unlock()
	return clone(s.entries)
}

// Commit the entire schedule before changing in-memory state. No credentials are stored.
func (s *Service) commit(next map[string]Entry) error {
	data, err := json.MarshalIndent(next, "", "  ")
	if err != nil {
		return err
	}
	f, err := os.CreateTemp(filepath.Dir(s.path), ".start-schedules-*")
	if err != nil {
		return err
	}
	name := f.Name()
	defer os.Remove(name)
	if _, err = f.Write(data); err != nil {
		f.Close()
		return err
	}
	if err = f.Sync(); err != nil {
		f.Close()
		return err
	}
	if err = f.Close(); err != nil {
		return err
	}
	if err = os.Rename(name, s.path); err != nil {
		return err
	}
	s.entries = next
	return nil
}

// Change sets one daily schedule per ID; empty clock removes the schedule.
// Saving an unchanged time preserves the daily execution marker.
func (s *Service) Change(ids []string, clock string) error {
	if len(ids) == 0 || (clock != "" && !ValidTime(clock)) {
		return fmt.Errorf("invalid schedule selection or time")
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	next := clone(s.entries)
	for _, id := range ids {
		if id == "" {
			return fmt.Errorf("empty account ID")
		}
		if clock == "" {
			delete(next, id)
		} else if next[id].Time != clock {
			next[id] = Entry{Time: clock}
		}
	}
	return s.commit(next)
}

// Tick only claims schedules matching the current local minute. Persist the claim
// before invoking the launcher so a process restart cannot launch the same entry twice.
// The callback returns a public status, not a password or raw error.
func (s *Service) Tick(now time.Time) error {
	day, clock := now.Format("2006-01-02"), now.Format("15:04")
	s.mu.Lock()
	next := clone(s.entries)
	var due []string
	for id, e := range next {
		if e.Time == clock && e.LastDay != day {
			e.LastDay = day
			e.Result = "Đã ghi nhận lịch"
			next[id] = e
			due = append(due, id)
		}
	}
	if len(due) == 0 {
		s.mu.Unlock()
		return nil
	}
	if err := s.commit(next); err != nil {
		s.mu.Unlock()
		return err
	}
	s.mu.Unlock()
	sort.Strings(due)
	var firstErr error
	for _, id := range due {
		select {
		case <-s.stop:
			return firstErr
		default:
		}
		s.mu.Lock()
		e, ok := s.entries[id]
		s.mu.Unlock()
		if !ok || e.Time != clock || e.LastDay != day {
			continue
		}
		result := s.launch(id)
		s.mu.Lock()
		e, ok = s.entries[id]
		if ok && e.Time == clock && e.LastDay == day {
			updated := clone(s.entries)
			e.Result = result
			updated[id] = e
			if err := s.commit(updated); err != nil && firstErr == nil {
				firstErr = err
			}
		}
		s.mu.Unlock()
	}
	return firstErr
}

func (s *Service) Start() {
	s.lifecycle.Lock()
	defer s.lifecycle.Unlock()
	if s.started || s.closed {
		return
	}
	s.started = true
	go func() {
		defer close(s.done)
		tick := time.NewTicker(time.Second)
		defer tick.Stop()
		for {
			select {
			case <-s.stop:
				return
			default:
			}
			if err := s.Tick(time.Now()); err != nil && s.report != nil {
				s.report(err)
			}
			select {
			case <-s.stop:
				return
			case <-tick.C:
			}
		}
	}()
}
func (s *Service) Stop() {
	s.lifecycle.Lock()
	if !s.closed {
		close(s.stop)
		s.closed = true
	}
	started := s.started
	s.lifecycle.Unlock()
	if started {
		<-s.done
	}
}
