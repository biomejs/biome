<!-- should generate diagnostics -->
<template>
  <a></a>
  <a>    </a>
  <a aria-hidden="true">content</a>
  <a aria-hidden>content</a>
  <a><span aria-hidden="true">content</span></a>
  <a><div aria-hidden="true"><span>nested content</span></div></a>

  <!-- Image without alt attribute -->
  <a><img /></a>

  <!-- Image with empty alt attribute -->
  <a><img alt="" /></a>

  <!-- Void elements that never provide accessible content -->
  <a><br /></a>
  <a><hr /></a>

  <!-- Hidden input is not accessible -->
  <a><input type="hidden" /></a>

  <!-- Labels alone do not provide anchor content -->
  <a aria-label="Navigate to dashboard"></a>
  <a title="Go to settings page"></a>
  <a aria-labelledby="dashboard-label"></a>
  <a :aria-label="label" />
  <a :title="label">    </a>

  <!-- A hidden slot is still hidden -->
  <a><slot aria-hidden="true" /></a>
  <a><slot aria-hidden="true"></slot></a>
</template>
