.PHONY: g0-real
g0-real:
	$(SWIFT) build -c $(BUILD_CONFIGURATION) $(SWIFT_CONFIGURATION) --product g0-containerization-probe
